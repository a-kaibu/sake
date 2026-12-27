//! クリティカルセクション (kernel32 の `InitializeCriticalSection`・`DeleteCriticalSection`) と、ゲストの中で動く
//! 出入り (sake の kernelbase.dll、guest/crt/kernelbase.c) が待つ・起こすときに呼ぶ口 (モジュール sake の
//! `SectionWait`・`SectionWake`)。
//!
//! 所有の状態は Windows (Vista 以降) と同じくゲストの `RTL_CRITICAL_SECTION` の欄だけが持つ (LockCount・
//! RecursionCount・OwningThread、一度でもスレッドが待ったセクションは LockSemaphore も -1)。互換層が持つのは、
//! セクションごとの自動で戻る合図 (待つスレッドを起こす) だけ。抜けるスレッドは待つスレッドがあれば一つを
//! 起こし、起きたスレッドは入り直す (Windows と同じく、起こしたスレッドへ所有を渡さない)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self};
use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, WaitMode, WaitOutcome, WaitStart};

use crate::win::api::unsupported;
use crate::win::{Pending, Reply, access_violation, state};
use crate::end::{End, or_limit};
use crate::guest::Va;
use sake_cpu::exec::MemFault;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use sake_kernel32_core::critical::{Placed, Slot, contended_spin, NO_DEBUG_INFO_FLAG};

pub mod shape;
use self::shape::Shape;


/// 一つのクリティカルセクションの、互換層が持つ部分。
#[derive(Debug, Save)]
pub struct Section {
    /// 待つスレッドを起こす合図 (初めて待つか起こすときに作る。[`wake_of`])。
    #[save(1)]
    pub wake: Option<ObjectId>,
    /// 待ったまま終わったスレッドの数 (ゲストの LockCount には数が残る)。
    #[save(2)]
    pub abandoned: u32,
    /// 初めてスレッドが待ったときに置いた記録のアドレス (DebugInfo が指す)。
    #[save(3)]
    pub record: Option<u32>,
}

/// 待たせたセクションの記録の置き場の使い方。Windows は初めてスレッドが待つときに記録を取り、
/// セクションの削除で返す。初期化し直しは記録を返さない (DebugInfo を記録なしの印に戻すだけ)。
#[derive(Debug, Default, Save)]
pub struct Records {
    /// 置き場のアドレス (初めてスレッドが待つときに取る)。
    #[save(1)]
    pool: Option<u32>,
    /// まだ一度も使っていない記録の最初の番号。
    #[save(2)]
    next: u32,
    /// 返された記録の番号 (後に返されたものから使う)。
    #[save(3)]
    free: Vec<u32>,
}

impl Records {
    /// 置き場 `pool` から記録を一つ取る。
    #[flux_rs::spec(fn(&mut Records, Shape, u32) -> Result<Option<u32>, End>)]
    fn take(&mut self, shape: Shape, pool: u32) -> Result<Option<u32>, End> {
        let slot = match self.free.last() {
            Some(&slot) => slot,
            None => self.next,
        };
        let Some(address) = shape.pool().record_at(Slot { pool, slot }) else {
            return Ok(None);
        };
        let next = if self.free.is_empty() { slot.checked_add(1).ok_or(state("記録の番号"))? } else { self.next };
        self.free.pop();
        self.next = next;
        Ok(Some(address))
    }

    /// アドレス `address` の記録を返す。
    #[flux_rs::spec(fn(&mut Records, Shape, u32) -> Result<(), End>)]
    pub fn give_back(&mut self, shape: Shape, address: u32) -> Result<(), End> {
        let slot = self.pool.and_then(|pool| shape.pool().slot_of(Placed { pool, address })).ok_or(state("置き場の外の記録"))?;
        self.free.push(slot);
        Ok(())
    }
}

/// 呼んだスレッドの Windows のスレッド ID。
pub fn caller<S: crate::win::ctx::DllState>(ctx: &Ctx<'_, '_, S>, thread: kome::ThreadId) -> Result<u32, End> {
    ctx.core().threads.get(&thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))
}

/// 初期化していないクリティカルセクションを渡された。
#[must_use]
pub fn unknown(api: &'static str) -> End {
    unsupported(api, Kernel32Case::UninitializedCriticalSection)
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
        shape.word().write(memory, base, head)?;
        shape.word().write(memory, base.wrapping_add(shape.blink()), head)
    })? {
        return Ok(Err(fault));
    }
    ctx.dll_mut().section_records.pool = Some(head);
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
    let spin_at = section.wrapping_add(shape.spin_count());
    let read = abi::batch(process, ctx.env(), |memory| Ok((shape.word().read(memory, section)?, memory.read_u32(spin_at)?)))?;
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
        let pool = match ctx.dll().section_records.pool {
            Some(pool) => pool,
            None => match pool(ctx, shape)? {
                Ok(pool) => pool,
                Err(fault) => return Ok(Err(fault)),
            },
        };
        let address = ctx.dll_mut().section_records.take(shape, pool)?.ok_or(unsupported(API, Kernel32Case::ContendedSectionRecordsFull))?;
        if let Some(entry) = ctx.dll_mut().sections.get_mut(&cs) {
            entry.record = Some(address);
        }
        return abi::batch(process, ctx.env(), |memory| {
            let head = Va::new(pool);
            let links = address.wrapping_add(shape.links());
            let tail = memory.read_u32(head.wrapping_add(shape.blink()))?;
            memory.write(Va::new(address), &shape.record(cs, pool, tail))?;
            shape.word().write(memory, Va::new(tail), links)?;
            shape.word().write(memory, head.wrapping_add(shape.blink()), links)?;
            shape.word().write(memory, section, address)?;
            memory.write_u32(spin_at, next)
        });
    };
    abi::batch(process, ctx.env(), |memory| {
        let contentions = Va::new(address).wrapping_add(shape.contentions());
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で、セクションの状態が無いと分かった所で止まる
///
/// 篩型で絞らない: セクションの番地はゲストが決める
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
pub(in crate::win) fn section_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (Va,)) -> Result<Reply, End> {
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
pub(in crate::win) fn section_wake(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (Va,)) -> Result<Reply, End> {
    let process = ctx.process();
    let wake = wake_of(ctx, "LeaveCriticalSection", cs.get())?;
    ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    Ok(Reply::Return(0))
}

/// 起こす合図を待った結果が、合図で解けたか (期限の無い一つの合図の待機は、合図でしか解けない)。
const fn handed(outcome: WaitOutcome) -> bool {
    match outcome {
        WaitOutcome::Signaled { .. } => true,
        WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted => false,
    }
}

/// 待っていたスレッドが起こされた。ゲストへ戻り、ゲストが待つ数から抜けて入り直す。
pub(in crate::win) const fn woken(outcome: WaitOutcome) -> Result<Reply, End> {
    if handed(outcome) { Ok(Reply::Return(0)) } else { Err(state("期限の無い一つの合図の待機が合図以外で解けた")) }
}

/// 待ったまま終わったスレッドを覚える。Windows と同じくゲストの LockCount の待つスレッドの数は減らさない
/// (guest/tls.golden の process.detach.section.lock_count)。削除はその数を待つスレッドに数えない。
#[flux_rs::spec(fn(&mut Kernel32, u32) -> Result<(), End>)]
pub(in crate::win) fn abandon(kernel32: &mut Kernel32, cs: u32) -> Result<(), End> {
    if let Some(section) = kernel32.sections.get_mut(&cs) {
        section.abandoned = section.abandoned.checked_add(1).ok_or(state("待ったまま終わったスレッドの数"))?;
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;
