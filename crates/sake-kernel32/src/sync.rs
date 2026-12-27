//! クリティカルセクション (kernel32 の `InitializeCriticalSection`・`DeleteCriticalSection`) と、ゲストの中で動く
//! 出入り (sake の kernelbase.dll、guest/crt/kernelbase.c) が待つ・起こすときに呼ぶ口 (モジュール sake の
//! `SectionWait`・`SectionWake`)。
//!
//! 所有の状態は Windows (Vista 以降) と同じくゲストの `RTL_CRITICAL_SECTION` の欄だけが持つ (LockCount・
//! RecursionCount・OwningThread、一度でもスレッドが待ったセクションは LockSemaphore も -1)。互換層が持つのは、
//! セクションごとの自動で戻る合図 (待つスレッドを起こす) だけ。抜けるスレッドは待つスレッドがあれば一つを
//! 起こし、起きたスレッドは入り直す (Windows と同じく、起こしたスレッドへ所有を渡さない)。

#[cfg(kani)]
mod proofs;

use sake::win::portable::SectionAt;
use sake::win::cases::Kernel32Case;
use kome::{WaitOutcome, Deadline, Interruptible, ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, WaitMode, WaitStart};
use sake::win::api::{unsupported, Api, FALSE, TRUE, api};
use sake::win::{Reply, state, Pending, abi, access_violation};
use sake::end::{End, or_limit};
use sake::win::ctx::{Ctx, FromArg};
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{Flags, Number};
use sake::win::abi::Guest;
use sake::win::error::WinError;
use sake::guest::Va;
use sake::win::env::Env;
use sake_cpu::exec::MemFault;
use sake::win::kernel32::{Kernel32, needs};
use sake_kernel32_core::critical::{DEFAULT_SPIN, ExInit, NO_DEBUG_INFO_FLAG, Request, SpinChange, SpinSet, Waiting, contended_spin, ex_request, given_spin, set_spin, unwaited};
use sake_kernel32_core::critical::records::{Section, Stray};
use sake_kernel32_core::critical::shape::{Links, RecordAt, Shape};

/// クリティカルセクションの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "InitializeCriticalSection", portable initialize_critical_section),
    api!(Kernel32, "InitializeCriticalSectionAndSpinCount", portable initialize_critical_section_and_spin_count),
    api!(Kernel32, "SetCriticalSectionSpinCount", set_critical_section_spin_count),
    api!(Kernel32, "InitializeCriticalSectionEx", portable initialize_critical_section_ex),
    api!(Kernel32, "DeleteCriticalSection", portable delete_critical_section),
];

/// クリティカルセクションの SpinCount の欄に置く値。引数から作るときは [`given_spin`] で決める。
#[derive(Clone, Copy)]
pub(super) struct Spin(u32);

sake::portable_low!(Spin);

impl FromArg for Spin {
    fn from_arg(raw: u32) -> Self {
        Spin(given_spin(raw))
    }
}

/// # 契約
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount)、合図の無い状態を作って 0。初期化済みのセクションなら (持ったままでも) 前の合図を手放して作り直す (Windows も欄を書き直すだけ) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作り、前の合図を手放す
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SectionAt,)) -> Result<Reply, End>)]
fn initialize_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (SectionAt,)) -> Result<Reply, End> {
    let cs = cs.at();
    Ok(initialize(ctx, "InitializeCriticalSection", cs, Spin(DEFAULT_SPIN))?.absent(Absent::Declined, Reply::Return(0)))
}

/// # 契約
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: InitializeCriticalSection と同じ欄で、SpinCount は渡した回数の下位 24 ビット (0 なら既定の印と回数)。TRUE を返し、最後のエラーは変えない。書けなければ access violation @test(sake::guests spincount::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
fn initialize_critical_section_and_spin_count(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin): (SectionAt, Spin)) -> Result<Reply, End> {
    let cs = cs.at();
    Ok(initialize(ctx, "InitializeCriticalSectionAndSpinCount", cs, spin)?.absent(Absent::Declined, Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: FORCE_DEBUG_INFO の旗は `Unsupported`。他は InitializeCriticalSectionAndSpinCount の拒むもの
/// - 後: `ex_request` が `Invalid` なら構造に書かずに FALSE と ERROR_INVALID_PARAMETER、`Static` なら構造に書かずに TRUE、`Fields` なら InitializeCriticalSection と同じ欄でその SpinCount を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests critsecex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SectionAt, Number, Flags)) -> Result<Reply, End>)]
fn initialize_critical_section_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin, flags): (SectionAt, Number, Flags)) -> Result<Reply, End> {
    let cs = cs.at();
    const API: &str = "InitializeCriticalSectionEx";
    match ex_request(Request { spin: spin.0, flags: flags.0 }) {
        ExInit::Invalid => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        ExInit::Static => Ok(Reply::Return(TRUE)),
        ExInit::ForcedDebugInfo => Err(unsupported(API, Kernel32Case::ForcedDebugInfo)),
        ExInit::Fields(count) => Ok(initialize(ctx, API, cs, Spin(count))?.absent(Absent::Declined, Reply::Return(TRUE))),
    }
}

/// `SetCriticalSectionSpinCount`。
///
/// # 契約
/// - 拒む: 初期化していないセクションは `Unsupported`。欄を読み書きできなければアクセス違反の例外
/// - 後: [`set_spin`] の欄を書いて前の回数を返す。最後のエラーは変えない (guest/numaspin.golden の spin) @test(sake::guests numaspin::the_default_host_matches_windows)
fn set_critical_section_spin_count(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, value): (Va, Number)) -> Result<Reply, End> {
    if !ctx.dll().sections.contains_key(&cs.get()) {
        return Err(unknown("SetCriticalSectionSpinCount"));
    }
    let field = Va::new(Shape::of(needs::word(ctx)).section_at(cs.get()).spin_count);
    let old = match ctx.read_or_raise::<[u8; 4]>(field)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let SpinSet { field: new, returned } = set_spin(SpinChange { old, value: value.0 });
    Ok(Reply::after(ctx.write_or_raise(field, &new.to_le_bytes())?, Reply::Return(returned)))
}

/// 欄を初期化して状態を作る (二つの初期化の共通)。
fn initialize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: Va, Spin(spin): Spin) -> Result<Option<Reply>, End> {
    let process = ctx.process();
    let at = ctx.at();
    let cs = base.get();
    let shape = Shape::of(needs::word(ctx));
    if let Some(abandoned) = ctx.dll().sections.get(&cs).map(|section| section.abandoned) {
        // 前の合図を待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける。
        let mut count = [0u8; 4];
        if let Err(fault) = abi::read_into(process, ctx.env(), Va::new(shape.section_at(cs).lock_count), &mut count).or_fault()? {
            return Ok(Some(Reply::Raise(access_violation(at.eip, fault))));
        }
        if !unwaited(Waiting { lock_count: u32::from_le_bytes(count), abandoned }) {
            return Err(unsupported(api, Kernel32Case::ReinitializeWaitedCriticalSection));
        }
    }
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), base, &shape.section(spin)).or_fault()? {
        return Ok(Some(Reply::Raise(access_violation(at.eip, fault))));
    }
    // 初期化し直し: 前の合図は欄からもう指されないので手放す。
    let old = ctx.dll_mut().sections.insert(cs, Section::default());
    if let Some(wake) = old.and_then(|section| section.wake) {
        ctx.env().kernel.release_object(process, wake)?;
    }
    Ok(None)
}

/// # 契約
/// - 拒む: 初期化していない、(待ったまま終わったスレッドの他に) 待つスレッドがある、欄を読めない、または合図を手放せなければ `End`
/// - 後: 状態と (作ってあれば) 起こす合図を手放し、ゲストの欄を 0 にして 0 (他のスレッドが持っていても。Windows は持ち主を確かめない) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
/// - 失敗: 変えうる ctx — 状態を消した後で合図を手放せずに止まる
/// - 順序: ゲストの欄 (待つスレッドの数と持ち主) を確かめてから状態を消す
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SectionAt,)) -> Result<Reply, End>)]
fn delete_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (SectionAt,)) -> Result<Reply, End> {
    let cs = cs.at();
    let process = ctx.process();
    let at = ctx.at();
    const API: &str = "DeleteCriticalSection";
    let shape = Shape::of(needs::word(ctx));
    let (wake, abandoned, record) = ctx.dll().sections.get(&cs.get()).map(|section| (section.wake, section.abandoned, section.record)).ok_or(unknown(API))?;
    let mut fields = [0u8; 4];
    if let Err(fault) = abi::read_into(process, ctx.env(), Va::new(shape.section_at(cs.get()).lock_count), &mut fields).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    // 待ったまま終わったスレッドは、LockCount に数が残っても待っていない。
    if !unwaited(Waiting { lock_count: u32::from_le_bytes(fields), abandoned }) {
        return Err(unsupported(API, Kernel32Case::DeleteWaitedCriticalSection));
    }
    if let Some(address) = record {
        if let Err(fault) = unlink_record(process, ctx.env(), shape, address)? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
        ctx.dll_mut().section_records.give_back(shape.pool(), address).map_err(|Stray| state("置き場の外の記録"))?;
    }
    ctx.dll_mut().sections.remove(&cs.get());
    if let Some(wake) = wake {
        ctx.env().kernel.release_object(process, wake)?;
    }
    if let Err(reply) = ctx.write_or_raise(cs, &shape.deleted())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// 記録 `address` を記録をつなぐ列から外し、0 で埋める (削除が記録を置き場へ返す前)。
#[flux_rs::spec(fn(ProcessId, &mut Env, Shape, u32) -> Result<Result<(), MemFault>, End>)]
fn unlink_record(process: ProcessId, env: &mut Env<'_>, shape: Shape, address: u32) -> Result<Result<(), MemFault>, End> {
    let links = shape.record_at(address).links;
    abi::batch(process, env, |memory| {
        let flink = memory.read_u32(Va::new(links))?;
        let blink = memory.read_u32(Va::new(shape.blink_at(links)))?;
        memory.write_word(shape.word(), Va::new(blink), flink)?;
        memory.write_word(shape.word(), Va::new(shape.blink_at(flink)), blink)?;
        memory.write(Va::new(address), &shape.cleared())
    })
}

/// 記録の置き場をシステムの範囲に取り、記録をつなぐ列の頭を空の列 (頭が自分を指す) にする
/// (利用者の範囲の確保の並びを変えない。Windows も ntdll の中の静的な記録から使う)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Shape) -> Result<Result<u32, MemFault>, End>)]
fn pool(ctx: &mut Ctx<'_, '_, Kernel32>, shape: Shape) -> Result<Result<u32, MemFault>, End> {
    let base = match needs::system_block(ctx, shape.pool().bytes())? {
        Ok(base) => base,
        Err(resource) => return Err(End::Limit(resource)),
    };
    let head = base.get();
    if let Err(fault) = abi::batch(ctx.process(), ctx.env(), |memory| {
        memory.write_word(shape.word(), base, head)?;
        memory.write_word(shape.word(), Va::new(shape.blink_at(head)), head)
    })? {
        return Ok(Err(fault));
    }
    ctx.dll_mut().section_records.place(head);
    Ok(Ok(head))
}

/// スレッドが待つ前に、Windows と同じく記録と SpinCount を書く: 初めて待つなら置き場から記録を取って
/// 記録をつなぐ列の終わりに加え (ContentionCount 1)、DebugInfo をその記録に向ける。記録があれば ContentionCount を
/// 一つ足す。記録を作らない印があれば記録も DebugInfo もそのまま。SpinCount は [`contended_spin`]
/// (guest/csreinit.golden の contended・contended2、guest/spinzero.golden)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Option<u32>) -> Result<Result<(), MemFault>, End>)]
fn note_contention(ctx: &mut Ctx<'_, '_, Kernel32>, cs: u32, record: Option<u32>) -> Result<Result<(), MemFault>, End> {
    const API: &str = "EnterCriticalSection";
    let process = ctx.process();
    let shape = Shape::of(needs::word(ctx));
    let section = Va::new(cs);
    let spin_at = Va::new(shape.section_at(cs).spin_count);
    let read = abi::batch(process, ctx.env(), |memory| Ok((memory.read_word(shape.word(), section)?, memory.read_u32(spin_at)?)))?;
    let (debug_info, spin) = match read {
        Ok(fields) => fields,
        Err(fault) => return Ok(Err(fault)),
    };
    let next = contended_spin(spin);
    if debug_info != record.map(u64::from).absent(Absent::Omitted, shape.word().ones()) {
        return Err(unsupported(API, Kernel32Case::ForeignSectionFields));
    }
    if spin & NO_DEBUG_INFO_FLAG != 0 {
        return abi::batch(process, ctx.env(), |memory| memory.write_u32(spin_at, next));
    }
    let Some(address) = record else {
        let pool = match ctx.dll().section_records.pool() {
            Some(pool) => pool,
            None => match pool(ctx, shape)? {
                Ok(pool) => pool,
                Err(fault) => return Ok(Err(fault)),
            },
        };
        let address = ctx.dll_mut().section_records.take(shape.pool()).ok_or(unsupported(API, Kernel32Case::ContendedSectionRecordsFull))?;
        if let Some(entry) = ctx.dll_mut().sections.get_mut(&cs) {
            entry.record = Some(address);
        }
        return abi::batch(process, ctx.env(), |memory| {
            let RecordAt { links, .. } = shape.record_at(address);
            let tail = memory.read_u32(Va::new(shape.blink_at(pool)))?;
            memory.write(Va::new(address), &shape.record(cs, Links { flink: pool, blink: tail }))?;
            memory.write_word(shape.word(), Va::new(tail), links)?;
            memory.write_word(shape.word(), Va::new(shape.blink_at(pool)), links)?;
            memory.write_word(shape.word(), section, address)?;
            memory.write_u32(spin_at, next)
        });
    };
    abi::batch(process, ctx.env(), |memory| {
        let contentions = Va::new(shape.record_at(address).contentions);
        let count = memory.read_u32(contentions)?;
        memory.write_u32(contentions, count.wrapping_add(1))?;
        memory.write_u32(spin_at, next)
    })
}

/// セクション `cs` の待つスレッドを起こす合図。無ければ作る。
///
/// 待つスレッドは数えられてから待ちに入るので、起こす側が先に来ることがある。どちらから来ても同じ合図を使う。
/// 一度も待たれないセクションには合図を作らない (体験版 47d8 は 1 万を超えるセクションを初期化する)。
///
/// # 契約
/// - 拒む: 初期化していないセクション、合図を作れなければ `End`
/// - 後: 前に作った合図。無ければ数 0・受け取ると減る合図を作って覚えたもの @test(sake::guests secmany::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作った後で、セクションの状態が無いと分かった所で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<ObjectId, End>)]
fn wake_of(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, cs: u32) -> Result<ObjectId, End> {
    if let Some(wake) = ctx.dll().sections.get(&cs).ok_or(unknown(api))?.wake {
        return Ok(wake);
    }
    let process = ctx.process();
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let wake = match or_limit(ctx.env().kernel.create_object(process, spec))? {
        Ok(object) => object,
        Err(resource) => return Err(End::Limit(resource)),
    };
    ctx.dll_mut().sections.get_mut(&cs).ok_or(unknown(api))?.wake = Some(wake);
    Ok(wake)
}

/// `SectionWait(cs)`: ゲストの EnterCriticalSection が待つスレッドに数えた後で、記録と SpinCount を書き、
/// 起こされるまで待つ。
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
pub(crate) fn section_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (Va,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let at = ctx.at();
    let record = ctx.dll().sections.get(&cs.get()).ok_or(unknown("EnterCriticalSection"))?.record;
    if let Err(fault) = note_contention(ctx, cs.get(), record)? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let wake = wake_of(ctx, "EnterCriticalSection", cs.get())?;
    match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Section { cs: cs.get() })),
        Ok(WaitStart::Done(outcome)) => woken(outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// `SectionWake(cs)`: ゲストの LeaveCriticalSection が、待つスレッドがあり起こしたスレッドが無いときに一つを起こす。
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
pub(crate) fn section_wake(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (Va,)) -> Result<Reply, End> {
    let process = ctx.process();
    let wake = wake_of(ctx, "LeaveCriticalSection", cs.get())?;
    ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    Ok(Reply::Return(0))
}

/// 初期化していないクリティカルセクションを渡された。
#[must_use]
pub fn unknown(api: &'static str) -> End {
    unsupported(api, Kernel32Case::UninitializedCriticalSection)
}

/// 起こす合図を待った結果が、合図で解けたか (期限の無い一つの合図の待機は、合図でしか解けない)。
const fn handed(outcome: WaitOutcome) -> bool {
    match outcome {
        WaitOutcome::Signaled { .. } => true,
        WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted => false,
    }
}

/// 待っていたスレッドが起こされた。ゲストへ戻り、ゲストが待つ数から抜けて入り直す。
pub const fn woken(outcome: WaitOutcome) -> Result<Reply, End> {
    if handed(outcome) { Ok(Reply::Return(0)) } else { Err(state("期限の無い一つの合図の待機が合図以外で解けた")) }
}
