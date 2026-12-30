//! クリティカルセクションの関数の処理。
//!
//! InitializeCriticalSection と、その AndSpinCount と Ex、SetCriticalSectionSpinCount、DeleteCriticalSection と、
//! ゲストの中で動く出入り (sake の kernelbase.dll、guest/crt/kernelbase.c) が待つ・起こすときに呼ぶ口
//! (モジュール sake の SectionWait・SectionWake)。
//!
//! 所有の状態は Windows (Vista 以降) と同じくゲストの `RTL_CRITICAL_SECTION` の欄だけが持つ (LockCount・
//! RecursionCount・OwningThread、一度でもスレッドが待ったセクションは LockSemaphore も -1)。互換層が持つのは、
//! セクションごとの自動で戻る合図 (待つスレッドを起こす) だけ。抜けるスレッドは待つスレッドがあれば一つを
//! 起こし、起きたスレッドは入り直す (Windows と同じく、起こしたスレッドへ所有を渡さない)。

mod contention;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::{Deadline, ObjectId, ThreadId, WaitMode};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SectionAt;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::records::{Critical, Section, Stray};
use super::shape::Shape;
use super::{DEFAULT_SPIN, ExInit, Request, SpinChange, SpinSet, Waiting, ex_request, given_spin, set_spin, unwaited};
use crate::cases::Kernel32Case;

/// クリティカルセクションの関数の触る所。
pub trait Criticals {
    /// 互換層が持つ状態。
    fn critical(&mut self) -> &mut Critical;

    /// 呼んだプログラムの番地の幅。
    fn width(&self) -> Word;

    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 呼んだスレッド。
    fn caller(&self) -> ThreadId;

    /// 受け取ると数が減る、数 0 の合図を作る。
    ///
    /// # Errors
    ///
    /// 作れなければ [`Halt`]。
    fn create_wake(&mut self) -> Result<ObjectId, Halt>;

    /// 合図 `signal` を 1 にする。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn wake(&mut self, signal: ObjectId) -> Result<(), Halt>;

    /// 合図 `signal` を手放す。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn release(&mut self, signal: ObjectId) -> Result<(), Halt>;

    /// システムの範囲に `len` バイトの領域を取る。
    ///
    /// # Errors
    ///
    /// 取れなければ [`Halt`]。
    fn system_block(&mut self, len: u32) -> Result<Va, Halt>;
}

/// 初期化していないクリティカルセクションを渡された。
fn unknown() -> Halt {
    Halt::Refused(Kernel32Case::UninitializedCriticalSection.into())
}

/// `at` の 32 ビットの語を読む。
fn read_u32(guest: &mut Guest<'_>, at: Va) -> Result<u32, Halt> {
    guest.read(at).map(u32::from_le_bytes)
}

/// セクション `cs` の LockCount の示すスレッドの他に、待つスレッドが無いか。
fn idle(state: &mut dyn Criticals, shape: Shape, cs: u32, abandoned: u32) -> Result<bool, Halt> {
    let lock_count = read_u32(&mut state.guest(), Va::new(shape.section_at(cs).lock_count))?;
    Ok(unwaited(Waiting { lock_count, abandoned }))
}

/// 欄を初期化して状態を作る (三つの初期化の共通)。
fn initialize(state: &mut dyn Criticals, base: Va, spin: u32) -> Result<(), Halt> {
    let cs = base.get();
    let shape = Shape::of(state.width());
    if let Some(abandoned) = state.critical().sections.get(&cs).map(|section| section.abandoned) {
        // 前の合図を待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける。
        if !idle(state, shape, cs, abandoned)? {
            return Err(Halt::Refused(Kernel32Case::ReinitializeWaitedCriticalSection.into()));
        }
    }
    state.guest().write(base, &shape.section(spin))?;
    // 初期化し直し: 前の合図は欄からもう指されないので手放す。
    let old = state.critical().sections.insert(cs, Section::default());
    if let Some(wake) = old.and_then(|section| section.wake) {
        state.release(wake)?;
    }
    Ok(())
}

/// `InitializeCriticalSection`。
///
/// # Errors
///
/// 書けないか、待つスレッドのあるセクションの初期化し直し。
///
/// # 契約
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount)、合図の無い状態を作って 0。初期化済みのセクションなら (持ったままでも) 前の合図を手放して作り直す (Windows も欄を書き直すだけ) @test(sake::guests csreinit::the_default_host_matches_windows)
pub fn initialize_critical_section(state: &mut dyn Criticals, (cs,): (SectionAt,)) -> Result<Answer, Halt> {
    initialize(state, cs.at(), DEFAULT_SPIN)?;
    Ok(Answer::new(0))
}

/// `InitializeCriticalSectionAndSpinCount`。
///
/// # Errors
///
/// [`initialize_critical_section`] と同じ。
///
/// # 契約
/// - 後: 同じ欄で、SpinCount は渡した回数の下位 24 ビット (0 なら既定の印と回数)。TRUE を返し、最後のエラーは変えない @test(sake::guests spincount::the_default_host_matches_windows)
pub fn initialize_critical_section_and_spin_count(state: &mut dyn Criticals, (cs, spin): (SectionAt, Number)) -> Result<Answer, Halt> {
    initialize(state, cs.at(), given_spin(spin.0))?;
    Ok(Answer::new(TRUE))
}

/// `InitializeCriticalSectionEx`。
///
/// # Errors
///
/// FORCE_DEBUG_INFO の旗は扱わない。他は [`initialize_critical_section`] と同じ。
///
/// # 契約
/// - 後: `ex_request` が `Invalid` なら構造に書かずに FALSE と ERROR_INVALID_PARAMETER、`Static` なら構造に書かずに TRUE、`Fields` なら同じ欄でその SpinCount を書いて TRUE (最後のエラーは変えない) @test(sake::guests critsecex::the_default_host_matches_windows) @test(the_extended_initialization_follows_the_request)
pub fn initialize_critical_section_ex(state: &mut dyn Criticals, (cs, spin, flags): (SectionAt, Number, Flags)) -> Result<Answer, Halt> {
    match ex_request(Request { spin: spin.0, flags: flags.0 }) {
        ExInit::Invalid => Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        ExInit::Static => Ok(Answer::new(TRUE)),
        ExInit::ForcedDebugInfo => Err(Halt::Refused(Kernel32Case::ForcedDebugInfo.into())),
        ExInit::Fields(count) => {
            initialize(state, cs.at(), count)?;
            Ok(Answer::new(TRUE))
        }
    }
}

/// `SetCriticalSectionSpinCount`。
///
/// # Errors
///
/// 初期化していないセクションは扱わない。欄を読み書きできなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: [`set_spin`] の欄を書いて前の回数を返す。最後のエラーは変えない (guest/numaspin.golden の spin) @test(sake::guests numaspin::the_default_host_matches_windows)
pub fn set_critical_section_spin_count(state: &mut dyn Criticals, (cs, value): (Va, Number)) -> Result<Answer, Halt> {
    if !state.critical().sections.contains_key(&cs.get()) {
        return Err(unknown());
    }
    let field = Va::new(Shape::of(state.width()).section_at(cs.get()).spin_count);
    let old = read_u32(&mut state.guest(), field)?;
    let SpinSet { field: new, returned } = set_spin(SpinChange { old, value: value.0 });
    state.guest().write(field, &new.to_le_bytes())?;
    Ok(Answer::new(returned))
}

/// `DeleteCriticalSection`。
///
/// # Errors
///
/// 初期化していないか、(待ったまま終わったスレッドの他に) 待つスレッドがあるセクションは扱わない。欄を読み書き
/// できなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: 状態と (作ってあれば) 起こす合図と記録を手放し、ゲストの欄を 0 にして 0 (他のスレッドが持っていても。Windows は持ち主を確かめない) @test(sake::guests csreinit::the_default_host_matches_windows)
pub fn delete_critical_section(state: &mut dyn Criticals, (cs,): (SectionAt,)) -> Result<Answer, Halt> {
    let cs = cs.at();
    let shape = Shape::of(state.width());
    let (wake, abandoned, record) = state.critical().sections.get(&cs.get()).map(|section| (section.wake, section.abandoned, section.record)).ok_or_else(unknown)?;
    // 待ったまま終わったスレッドは、LockCount に数が残っても待っていない。
    if !idle(state, shape, cs.get(), abandoned)? {
        return Err(Halt::Refused(Kernel32Case::DeleteWaitedCriticalSection.into()));
    }
    if let Some(address) = record {
        contention::unlink(&mut state.guest(), shape, address)?;
        state.critical().records.give_back(shape.pool(), address).map_err(|Stray| Halt::Broken(Broken::State("置き場の外の記録")))?;
    }
    state.critical().sections.remove(&cs.get());
    if let Some(wake) = wake {
        state.release(wake)?;
    }
    state.guest().write(cs, &shape.deleted())?;
    Ok(Answer::new(0))
}

/// セクション `cs` の待つスレッドを起こす合図。無ければ作る。
///
/// 待つスレッドは数えられてから待ちに入るので、起こす側が先に来ることがある。どちらから来ても同じ合図を使う。
/// 一度も待たれないセクションには合図を作らない (体験版 47d8 は 1 万を超えるセクションを初期化する)。
fn wake_of(state: &mut dyn Criticals, cs: u32) -> Result<ObjectId, Halt> {
    if let Some(wake) = state.critical().sections.get(&cs).ok_or_else(unknown)?.wake {
        return Ok(wake);
    }
    let wake = state.create_wake()?;
    state.critical().sections.get_mut(&cs).ok_or_else(unknown)?.wake = Some(wake);
    Ok(wake)
}

/// `SectionWait` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waited;

/// 起こす合図を待った結果が、合図で解けたか (期限の無い一つの合図の待機は、合図でしか解けない)。
const fn handed(woken: Woken) -> bool {
    match woken {
        Woken::Signaled(_) => true,
        Woken::All | Woken::TimedOut | Woken::Alerted | Woken::Refused => false,
    }
}

/// `SectionWait(cs)`: ゲストの EnterCriticalSection が待つスレッドに数えた後で、記録と SpinCount を書き、
/// 起こされるまで待つ。起こされたらゲストへ戻り、ゲストが待つ数から抜けて入り直す。
pub struct SectionWait;

impl Operation for SectionWait {
    type Args = (Va,);
    type State<'a> = &'a mut dyn Criticals;
    type Ask = Wait;
    type Next = Waited;

    fn start(state: &mut dyn Criticals, (cs,): (Va,)) -> Result<Step<Wait, Waited>, Halt> {
        let record = state.critical().sections.get(&cs.get()).ok_or_else(unknown)?.record;
        contention::note(state, cs.get(), record)?;
        let wake = wake_of(state, cs.get())?;
        let thread = state.caller();
        state.critical().waiting.insert(thread, cs.get());
        Ok(Step::Ask(Wait { signals: Signals::One(wake), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false }, Waited))
    }

    fn resume(state: &mut dyn Criticals, _: Waited, woken: Woken) -> Result<Step<Wait, Waited>, Halt> {
        let thread = state.caller();
        state.critical().waiting.remove(&thread);
        if handed(woken) {
            Ok(Step::Done(Answer::new(0)))
        } else if woken == Woken::Refused {
            Err(Halt::Exhausted(kome::Resource::Objects))
        } else {
            Err(Halt::Broken(Broken::State("期限の無い一つの合図の待機が合図以外で解けた")))
        }
    }
}

/// `SectionWake(cs)`: ゲストの LeaveCriticalSection が、待つスレッドがあり起こしたスレッドが無いときに一つを起こす。
///
/// # Errors
///
/// 初期化していないセクションは扱わない。
///
/// # 契約
/// - 後: セクションの合図 (無ければ作る) を 1 にする @test(sake::guests secmany::the_default_host_matches_windows)
pub fn section_wake(state: &mut dyn Criticals, (cs,): (Va,)) -> Result<Answer, Halt> {
    let wake = wake_of(state, cs.get())?;
    state.wake(wake)?;
    Ok(Answer::new(0))
}
