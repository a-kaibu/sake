//! 番地ごとの、待つスレッドの列の口。
//!
//! 細い読み書きの錠 (SRWLOCK)・条件変数・一度だけの初期化 (INIT_ONCE)・番地の値の待ち (WaitOnAddress) が待つ・起こすときに、
//! sake の kernelbase.dll (guest/crt/kernelbase.c) が呼ぶ口 (モジュール sake の `ParkEnter`・`ParkMatching`・`ParkWait`・`ParkWake`)。
//!
//! 錠や変数の状態はゲストの 4 バイトの語だけが持ち、規則も全てゲストの C にある。互換層が持つのは、並んだ順のスレッドの
//! 列と、スレッドごとの一つの起こす合図だけ。列に加わる (`ParkEnter`) のと眠る (`ParkWait`) のを分けるのは、条件変数が
//! 列に加わってから錠を手放し、その後で眠るため。間に起こされれば、合図が残っていて眠らずに戻る。

#[cfg(test)]
mod tests;

use kome::{ObjectId, ThreadId, WaitMode};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{Bool32, DataLength, Millis, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};
use sake_winapi::word::{FALSE, TRUE};

use super::calls::{Clock, deadline_after};
use super::line::Wake;
use super::parking::Parking;
use crate::thread::frames::Clear;

/// 列の関数の触る所。
pub trait Benches {
    /// 呼んだスレッド。
    fn caller(&self) -> ThreadId;

    /// 列と起こす合図。
    fn parking(&mut self) -> &mut Parking<ThreadId, ObjectId>;

    /// 呼んだスレッドの起こす合図。無ければ作る。
    ///
    /// # Errors
    ///
    /// 作れなければ [`Halt`]。
    fn own_signal(&mut self) -> Result<ObjectId, Halt>;

    /// 合図 `signal` を 1 にする。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn raise(&mut self, signal: ObjectId) -> Result<(), Halt>;

    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 時計。
    fn clock(&mut self) -> Clock<'_>;
}

/// `ParkEnter(address, expected, desired, exclusive)`: 語が `expected` のままなら `desired` にして、呼んだスレッドを列に加える。
///
/// # Errors
///
/// 起こす合図を作れないか、語に触れられない。
///
/// # 契約
/// - 後: 語が `expected` なら `desired` を書き、呼んだスレッドを列の終わりに加えて TRUE。他は何も変えずに FALSE @test(sake::guests srwlock::the_default_host_matches_windows) @test(a_thread_joins_only_while_the_word_is_as_seen)
/// - 順序: 合図を作り、語を変えてから列に加える
pub fn park_enter(state: &mut dyn Benches, (address, expected, desired, exclusive): (Va, Number, Number, Bool32)) -> Result<Answer, Halt> {
    state.own_signal()?;
    let mut guest = state.guest();
    if u32::from_le_bytes(guest.read(address)?) != expected.0 {
        return Ok(Answer::new(FALSE));
    }
    guest.write(address, &desired.0.to_le_bytes())?;
    let thread = state.caller();
    state.parking().lines.join(address.get(), thread, exclusive.0 != 0);
    Ok(Answer::new(TRUE))
}

/// `ParkMatching(address, compare, size)`: `address` からの `size` バイトが `compare` と同じなら、呼んだスレッドを列に加える。
///
/// # Errors
///
/// 起こす合図を作れないか、値に触れられない。`size` が 8 を超えるのは内部の障害。
///
/// # 契約
/// - 後: 同じなら呼んだスレッドを列の終わりに加えて TRUE、違えば FALSE。ゲストのメモリは変えない。8 バイトは `address` に書けなくても [`Halt::Fault`] @test(sake::guests waitaddr::the_default_host_matches_windows) @test(a_thread_joins_only_while_the_word_is_as_seen)
pub fn park_matching(state: &mut dyn Benches, (address, compare, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    state.own_signal()?;
    let mut seen = [0; 8];
    let mut expected = [0; 8];
    let size = sake_num::host_len(size.0);
    let (Some(seen), Some(expected)) = (seen.get_mut(..size), expected.get_mut(..size)) else {
        return Err(Halt::Broken(Broken::State("番地の値の大きさ")));
    };
    let mut guest = state.guest();
    // Windows は 8 バイトの値を LOCK CMPXCHG8B で読むので、書けない番地では書く例外になる (guest/waitaddr.golden の fixed.size8)。
    if size == 8 {
        guest.writable(address, size)?;
    }
    guest.read_into(address, seen)?;
    guest.read_into(compare, expected)?;
    if seen != expected {
        return Ok(Answer::new(FALSE));
    }
    let thread = state.caller();
    state.parking().lines.join(address.get(), thread, false);
    Ok(Answer::new(TRUE))
}

/// `ParkWake(address, how, mark)`: 列の先頭から `how` の数だけ起こす。
///
/// # Errors
///
/// 知らない `how`、合図の無いスレッドが並んでいる、合図を送れない、または語に触れられない。
///
/// # 契約
/// - 後: [`super::line::Lines::take`] の取り出すスレッドを列から外し、並んだ順に合図を送る。列が空になれば語の `mark` のビットを 0 にして 0 @test(sake::guests srwlock::the_default_host_matches_windows) @test(waking_the_last_thread_clears_the_mark)
/// - 順序: 列から外し、語の印を消してから合図を送る
pub fn park_wake(state: &mut dyn Benches, (address, how, mark): (Va, Number, Number)) -> Result<Answer, Halt> {
    let how = Wake::named(how.0).ok_or(Halt::Broken(Broken::State("列から起こす数の種類")))?;
    let taken = state.parking().lines.take(address.get(), how);
    clear_mark(state, address, mark.0)?;
    for thread in taken {
        let signal = state.parking().signal(thread).ok_or(Halt::Broken(Broken::State("並んだスレッドの起こす合図が無い")))?;
        state.raise(signal)?;
    }
    Ok(Answer::new(0))
}

/// 列が空になった `address` の語の、`mark` のビットを 0 にする (`mark` が 0 なら語に触れない)。
fn clear_mark(state: &mut dyn Benches, address: Va, mark: u32) -> Result<(), Halt> {
    if mark == 0 || state.parking().lines.any_at(address.get()) {
        return Ok(());
    }
    let mut guest = state.guest();
    let old = u32::from_le_bytes(guest.read(address)?);
    guest.write(address, &Clear { flags: old, mask: mark }.apply().to_le_bytes())
}

/// `ParkWait` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Parked {
    /// 並んでいる語の番地。
    address: u32,
    /// 列が空になれば消すビット。
    mark: u32,
}

/// `ParkWait(address, milliseconds, mark)`: 列に加わったスレッドが、起こされるか時間切れになるまで待つ。起こされれば
/// TRUE、時間切れなら列から外れて (列が空なら語の `mark` のビットを 0 にして) FALSE。
pub struct ParkWait;

impl Operation for ParkWait {
    type Args = (Va, Millis, Number);
    type State<'a> = &'a mut dyn Benches;
    type Ask = Wait;
    type Next = Parked;

    fn start(state: &mut dyn Benches, (address, millis, mark): (Va, Millis, Number)) -> Result<Step<Wait, Parked>, Halt> {
        let clock = state.clock();
        let deadline = deadline_after(clock.periods, clock.now, millis.0);
        let signal = state.own_signal()?;
        let wait = Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline, alertable: false };
        Ok(Step::Ask(wait, Parked { address: address.get(), mark: mark.0 }))
    }

    fn resume(state: &mut dyn Benches, Parked { address, mark }: Parked, woken: Woken) -> Result<Step<Wait, Parked>, Halt> {
        match woken {
            Woken::Signaled(_) => Ok(Step::Done(Answer::new(TRUE))),
            Woken::TimedOut => {
                let thread = state.caller();
                if !state.parking().lines.leave(address, thread) {
                    return Err(Halt::Broken(Broken::State("時間切れのスレッドが列に無い")));
                }
                clear_mark(state, Va::new(address), mark)?;
                Ok(Step::Done(Answer::new(FALSE)))
            }
            Woken::Refused => Err(Halt::Exhausted(kome::Resource::Objects)),
            Woken::All | Woken::Alerted => Err(Halt::Broken(Broken::State("列の待ちが合図と時間切れの他で解けた"))),
        }
    }
}
