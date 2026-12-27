//! ヒープの錠 (HeapLock・HeapUnlock) と、ヒープを歩く HeapWalk。
//!
//! 錠は HeapLock を呼んだスレッドだけが持ち、重ねて入れる (guest/heaplock.golden の depth.*)。持つ間、他のスレッドの
//! HeapAlloc・HeapReAlloc・HeapFree・HeapValidate・HeapCompact・HeapLock と Local・Global の確保と解放は、空くまで待ってから
//! 初めからやり直す。HeapSize・HeapWalk と HEAP_NO_SERIALIZE の呼び出し、HEAP_NO_SERIALIZE で作ったヒープは待たない。

use sake_kernel32_core::memory::heap::walk::{Area, Kind, Step, walk};
use sake_num::{Absent, OrAbsent as _};
use sake::win::kernel32::heap::{PROCESS_HEAP, Which, check};
use crate::heap::HEADER;
use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, abi, state};
use sake::win::abi::Guest;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::{Flags, HeapHandle};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::word::Word;
use sake::win::kernel32::heap::serial::serialized;

/// ERROR_NO_MORE_ITEMS
const NO_MORE_ITEMS: WinError = WinError::code::<259>();

/// PROCESS_HEAP_REGION・PROCESS_HEAP_UNCOMMITTED_RANGE・PROCESS_HEAP_ENTRY_BUSY
const REGION: u16 = 0x0001;

const UNCOMMITTED: u16 = 0x0002;

const BUSY: u16 = 0x0004;

/// プロセスのヒープの錠を他のスレッドが持つなら、待つ答え ([`serialized`])。Local と Global のメモリが使う。
///
/// # 契約
/// - 後: [`serialized`] をプロセスのヒープで呼んだ答え @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 変える: ctx
pub fn serialized_process(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    serialized(ctx, HeapHandle(PROCESS_HEAP), Flags(0))
}

/// ヒープ `heap` を壊すので、錠を捨てる。
///
/// # 契約
/// - 拒む: 他のスレッドが持つか待つスレッドがあれば `End`
/// - 後: そのヒープの錠を忘れる @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn destroyed(ctx: &mut Ctx<'_, '_, Kernel32>, heap: u32) -> Result<(), End> {
    let thread = ctx.thread();
    if ctx.dll().heaps.locks.get(&heap).is_some_and(|lock| lock.held_by_other(thread) || lock.awaited()) {
        return Err(unsupported("HeapDestroy", Kernel32Case::HeapLockedDestroy));
    }
    ctx.dll_mut().heaps.locks.remove(&heap);
    Ok(())
}

/// # 契約
/// - 拒む: [`check`] の拒むハンドルなら `End`
/// - 後: 錠を取って TRUE (最後のエラーは変えない)。他のスレッドが持てば空くまで待つ @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn heap_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (HeapHandle,)) -> Result<Reply, End> {
    check(ctx, "HeapLock", heap, Flags(0))?;
    if let Some(reply) = serialized(ctx, heap, Flags(0))? {
        return Ok(reply);
    }
    let thread = ctx.thread();
    ctx.dll_mut().heaps.locks.entry(heap.0).or_default().enter(thread).ok_or(state("ヒープの錠の深さがあふれた"))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`check`] の拒むハンドル、呼んだスレッドが持たない錠なら `End`
/// - 後: 一つ出て TRUE。空けば待つスレッドの一つを起こす @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn heap_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (HeapHandle,)) -> Result<Reply, End> {
    const API: &str = "HeapUnlock";
    check(ctx, API, heap, Flags(0))?;
    let thread = ctx.thread();
    let process = ctx.process();
    let (kernel32, _, env) = ctx.parts();
    let lock = kernel32.heaps.locks.get_mut(&heap.0).ok_or(unsupported(API, Kernel32Case::HeapUnlockWithoutLock))?;
    lock.leave(thread).ok_or(unsupported(API, Kernel32Case::HeapUnlockWithoutLock))?;
    lock.pass(env, process)?;
    Ok(Reply::Return(TRUE))
}

/// PROCESS_HEAP_ENTRY の欄の位置。
struct Layout {
    word: Word,
}

impl Layout {
    /// 全体の長さと、lpData の後の欄の始まり。
    const fn sizes(&self) -> (usize, usize) {
        match self.word {
            Word::Narrow => (28, 4),
            Word::Wide => (40, 8),
        }
    }
}

/// # 契約
/// - 拒む: [`check`] の拒むハンドル、続きの項目がヒープに無ければ `End`
/// - 後: lpData が NULL なら初めの項目、他はその次の項目を書いて TRUE。次が無ければ ERROR_NO_MORE_ITEMS で FALSE。項目の欄は領域 (REGION)・使っているブロック (BUSY)・空いた範囲・確定していない範囲 (UNCOMMITTED_RANGE) @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn heap_walk(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, entry): (HeapHandle, Va)) -> Result<Reply, End> {
    const API: &str = "HeapWalk";
    let which = check(ctx, API, heap, Flags(0))?;
    let layout = Layout { word: needs::word(ctx) };
    let (length, fields) = layout.sizes();
    let mut bytes = vec![0u8; length];
    abi::read_into(ctx.process(), ctx.env(), entry, &mut bytes).or_unsupported(API, Kernel32Case::UnreadableWritableMemory)?;
    let data = u32::from_le_bytes(bytes.get(..4).and_then(|four| four.try_into().ok()).ok_or(state("項目が短い"))?);
    let flags = bytes.get(fields.saturating_add(6)..fields.saturating_add(8)).and_then(|two| two.try_into().ok()).map(u16::from_le_bytes).ok_or(state("項目が短い"))?;
    let previous = (data != 0).then_some((data, kind_of(flags)));
    let heaps = &ctx.dll().heaps;
    let (blocks, areas) = match which {
        Which::Process => (&heaps.process, heaps.process.areas()),
        Which::Made(handle) => {
            let made = heaps.made.get(&handle).ok_or(state("作ったヒープでない"))?;
            let first = Area { base: handle, header: HEADER, committed: made.reserved.committed, end: made.reserved.end };
            let mut areas = vec![first];
            areas.extend(made.heap.areas());
            (&made.heap, areas)
        }
    };
    let found = match walk(blocks, &areas, previous) {
        Step::Next(found) => found,
        Step::Done => return ctx.fail(NO_MORE_ITEMS, FALSE),
        Step::Stale => return Err(unsupported(API, Kernel32Case::HeapWalkStaleEntry)),
    };
    bytes.fill(0);
    let put = |bytes: &mut Vec<u8>, at: usize, value: &[u8]| -> Result<(), End> {
        bytes.get_mut(at..at.saturating_add(value.len())).ok_or(state("項目が短い"))?.copy_from_slice(value);
        Ok(())
    };
    let wflags = match found.kind {
        Kind::Region => REGION,
        Kind::Busy => BUSY,
        Kind::Free => 0,
        Kind::Uncommitted => UNCOMMITTED,
    };
    put(&mut bytes, 0, &found.at.to_le_bytes())?;
    put(&mut bytes, fields, &found.size.to_le_bytes())?;
    // 使っているブロックの容量と頼まれた大きさの差は揃え (16 バイトまで) より小さいので、下の 1 バイトが全て。
    let [overhead, ..] = found.overhead.to_le_bytes();
    put(&mut bytes, fields.saturating_add(4), &[overhead, found.region])?;
    put(&mut bytes, fields.saturating_add(6), &wflags.to_le_bytes())?;
    if found.kind == Kind::Region {
        let area = areas.get(usize::from(found.region)).ok_or(state("歩く領域が無い"))?;
        let union = fields.saturating_add(8);
        let (pointers, stride) = match layout.word {
            Word::Narrow => (union.saturating_add(8), 4),
            Word::Wide => (union.saturating_add(8), 8),
        };
        put(&mut bytes, union, &area.committed.saturating_sub(area.base).to_le_bytes())?;
        put(&mut bytes, union.saturating_add(4), &area.end.saturating_sub(area.committed).to_le_bytes())?;
        put(&mut bytes, pointers, &area.base.saturating_add(area.header).to_le_bytes())?;
        put(&mut bytes, pointers.saturating_add(stride), &area.end.to_le_bytes())?;
    }
    abi::write_bytes(ctx.process(), ctx.env(), entry, &bytes).or_unsupported(API, Kernel32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

/// 前の項目の旗の指す種類。
///
/// # 契約
/// - 後: REGION・UNCOMMITTED_RANGE・BUSY の順に見て、どれも無ければ空いた範囲 @test(sake::guests heaplock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u16 の全ての値をとる
fn kind_of(flags: u16) -> Kind {
    let has = |bit: u16| (flags & bit != 0).then_some(());
    has(REGION).map(|()| Kind::Region).or_else(|| has(UNCOMMITTED).map(|()| Kind::Uncommitted)).or_else(|| has(BUSY).map(|()| Kind::Busy)).absent(Absent::Unset, Kind::Free)
}
