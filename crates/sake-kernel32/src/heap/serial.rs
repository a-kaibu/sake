//! ヒープの錠 (HeapLock・HeapUnlock) と、ヒープを歩く HeapWalk。
//!
//! 錠は HeapLock を呼んだスレッドだけが持ち、重ねて入れる (guest/heaplock.golden の depth.*)。持つ間、他のスレッドの
//! HeapAlloc・HeapReAlloc・HeapFree・HeapValidate・HeapCompact・HeapLock と Local・Global の確保と解放は、空くまで待ってから
//! 初めからやり直す。HeapSize・HeapWalk と HEAP_NO_SERIALIZE の呼び出し、HEAP_NO_SERIALIZE で作ったヒープは待たない。

use sake_kernel32_core::memory::heaps::PROCESS_HEAP;
use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Flags, HeapHandle};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::heap::serial::serialized;
use sake::win::kernel32::heap::with_arena;
use sake_kernel32_core::memory::heaps::Target;

/// プロセスのヒープの錠を他のスレッドが持つなら、待つ答え。Local と Global のメモリが使う。
///
/// # Errors
/// kome の失敗。
pub fn serialized_process(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    serialized(ctx, HeapHandle(PROCESS_HEAP), Flags(0))
}

/// ヒープ `heap` を壊すので、錠を捨てる。
///
/// # 契約
/// - 拒む: 他のスレッドが持つか待つスレッドがあれば `End`
/// - 後: そのヒープの錠を忘れる @test(sake::guests heaplock::the_default_host_matches_windows)
pub(super) fn destroyed(ctx: &mut Ctx<'_, '_, Kernel32>, heap: u32) -> Result<(), End> {
    let thread = ctx.thread();
    if ctx.dll().heap_locks.get(&heap).is_some_and(|lock| lock.held_by_other(thread) || lock.awaited()) {
        return Err(unsupported("HeapDestroy", Kernel32Case::HeapLockedDestroy));
    }
    ctx.dll_mut().heap_locks.remove(&heap);
    Ok(())
}

/// # 契約
/// - 拒む: [`check`] の拒むハンドルなら `End`
/// - 後: 錠を取って TRUE (最後のエラーは変えない)。他のスレッドが持てば空くまで待つ @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作った後で止まる
pub(super) fn heap_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (HeapHandle,)) -> Result<Reply, End> {
    with_arena(ctx, "HeapLock", |arena| arena.heaps.which(Target { heap: heap.0, flags: 0 }))?;
    if let Some(reply) = serialized(ctx, heap, Flags(0))? {
        return Ok(reply);
    }
    let thread = ctx.thread();
    ctx.dll_mut().heap_locks.entry(heap.0).or_default().enter(thread).ok_or(state("ヒープの錠の深さがあふれた"))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`check`] の拒むハンドル、呼んだスレッドが持たない錠なら `End`
/// - 後: 一つ出て TRUE。空けば待つスレッドの一つを起こす @test(sake::guests heaplock::the_default_host_matches_windows)
pub(super) fn heap_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (HeapHandle,)) -> Result<Reply, End> {
    const API: &str = "HeapUnlock";
    with_arena(ctx, API, |arena| arena.heaps.which(Target { heap: heap.0, flags: 0 }))?;
    let thread = ctx.thread();
    let process = ctx.process();
    let (kernel32, _, env) = ctx.parts();
    let lock = kernel32.heap_locks.get_mut(&heap.0).ok_or(unsupported(API, Kernel32Case::HeapUnlockWithoutLock))?;
    lock.leave(thread).ok_or(unsupported(API, Kernel32Case::HeapUnlockWithoutLock))?;
    lock.pass(env, process)?;
    Ok(Reply::Return(TRUE))
}

pub(super) fn heap_walk(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, entry): (HeapHandle, Va)) -> Result<Reply, End> {
    let answer = with_arena(ctx, "HeapWalk", |arena| arena.heap_walk(heap.0, entry))?;
    crate::heap::answered(ctx, answer)
}
