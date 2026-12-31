//! Global と Local のメモリの API。手とブロックの規則は `sake_kernel32_core::memory::heaps::global` にある。
//!
//! 確保・伸縮・大きさ・解放は、他のスレッドがプロセスのヒープの錠を持つなら、空くまで待ってから呼び直す。

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, HeapHandle, Hglobal};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::heap::seat::block_seat;
use sake::win::kernel32::heap::serial::serialized;
use sake::win::kernel32::heap::with_blocks;
use sake_kernel32_core::memory::heaps::PROCESS_HEAP;
use sake_kernel32_core::memory::heaps::global::entry::{self, Allocate, BlockOp, Global, InProcessTurn, Local, Measure, Reallocate, Release};
use sake_kernel32_core::memory::moveable::{DDESHARE, Family, MOVEABLE, ZEROINIT};

pub use sake_kernel32_core::memory::heaps::global::Contents;

/// Global と Local のメモリの関数。
pub static APIS: [Api; 16] = [
    api!(Kernel32, "GlobalAlloc", step(block_seat) InProcessTurn<Global, Allocate>),
    api!(Kernel32, "GlobalReAlloc", narrow step(block_seat) InProcessTurn<Global, Reallocate>),
    api!(Kernel32, "GlobalLock", pure(block_seat) entry::lock::<Global>),
    api!(Kernel32, "GlobalUnlock", pure(block_seat) entry::unlock::<Global>),
    api!(Kernel32, "GlobalHandle", narrow pure(block_seat) entry::handle_of::<Global>),
    api!(Kernel32, "GlobalSize", step(block_seat) InProcessTurn<Global, Measure>),
    api!(Kernel32, "GlobalFlags", pure(block_seat) entry::flags::<Global>),
    api!(Kernel32, "GlobalFree", step(block_seat) InProcessTurn<Global, Release>),
    api!(Kernel32, "LocalAlloc", step(block_seat) InProcessTurn<Local, Allocate>),
    api!(Kernel32, "LocalReAlloc", narrow step(block_seat) InProcessTurn<Local, Reallocate>),
    api!(Kernel32, "LocalLock", narrow pure(block_seat) entry::lock::<Local>),
    api!(Kernel32, "LocalUnlock", narrow pure(block_seat) entry::unlock::<Local>),
    api!(Kernel32, "LocalHandle", narrow pure(block_seat) entry::handle_of::<Local>),
    api!(Kernel32, "LocalSize", step(block_seat) InProcessTurn<Local, Measure>),
    api!(Kernel32, "LocalFlags", narrow pure(block_seat) entry::flags::<Local>),
    api!(Kernel32, "LocalFree", step(block_seat) InProcessTurn<Local, Release>),
];

/// Global の組の `op` をして、値を返す。他の DLL の関数の中から呼ぶので、最後のエラーは API と同じに書く。
fn performed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, op: BlockOp) -> Result<u32, End> {
    let answer = with_blocks(ctx, api, |blocks| blocks.perform(Family::Global, op))?;
    if let Some(error) = answer.error {
        ctx.set_last_error(error)?;
    }
    Ok(answer.value)
}

/// [`performed`] の前に、プロセスのヒープの順番が来ていることを確かめる。他の DLL の関数は途中で待てない。
fn in_turn(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, op: BlockOp) -> Result<u32, End> {
    if serialized(ctx, HeapHandle(PROCESS_HEAP), Flags(0))?.is_some() {
        return Err(sake::win::state("他のスレッドがヒープの錠を持つ間のブロックの操作"));
    }
    performed(ctx, api, op)
}

/// 手の指すブロックの中身の場所と大きさ (クリップボードが読み書きする)。
///
/// # 契約
/// - 拒む: ブロックでない手、捨てたブロックなら `End`
/// - 後: 固定のブロックか動かせるブロックの、中身の場所と頼まれた大きさ @test(sake::guests clipboard::the_default_host_matches_windows) @test(sake::guests webhost::the_default_host_matches_windows)
pub fn block_contents(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<(u32, u32), End> {
    let block = contents(ctx, api, handle)?;
    if block.at == 0 { Err(unsupported(api, Kernel32Case::DiscardedMoveableBlock)) } else { Ok((block.at, block.size)) }
}

/// 手が動かせるブロックか。
///
/// # 契約
/// - 拒む: ブロックでない手なら `End`
/// - 後: 動かせるブロックなら真、固定のブロックなら偽 @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn is_moveable(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<bool, End> {
    with_blocks(ctx, api, |blocks| blocks.is_moveable(handle))
}

/// `bytes` バイトの動かせるブロックを `GlobalAlloc(GMEM_MOVEABLE)` と同じく取る。
///
/// # 契約
/// - 拒む: ヒープを足す途中で止まれば `End`
/// - 後: 手と中身の場所。取れなければ `None` (最後のエラーは ERROR_NOT_ENOUGH_MEMORY) @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `GlobalAlloc` と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<(u32, u32)>, End>)]
pub fn alloc_moveable(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, bytes: u32) -> Result<Option<(u32, u32)>, End> {
    match in_turn(ctx, api, BlockOp::Alloc { flags: MOVEABLE, bytes })? {
        0 => Ok(None),
        handle => block_contents(ctx, api, handle).map(|(at, _)| Some((handle, at))),
    }
}

/// 手 `handle` のブロックの今の中身 (GlobalLock で借りる場所と GlobalSize の大きさ)。
///
/// # 契約
/// - 拒む: ブロックでない手なら `End`
/// - 後: 中身の場所と頼まれた大きさ (捨てたブロックは 0 と 0)、鍵を掛けて外すと最後のエラーを 0 にするか。鍵の数は変えない @test(sake::guests olestream::the_default_host_matches_windows)
pub fn contents(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Contents, End> {
    with_blocks(ctx, api, |blocks| blocks.contents(handle))
}

/// 中身の無い動かせるブロック (CreateStreamOnHGlobal が NULL の代わりに作る `GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, 0)`)。
///
/// # 契約
/// - 拒む: `GlobalAlloc` の拒むものと、取れないときは `End`
/// - 後: 捨てた印の付いた、DDE の共有の印のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `GlobalAlloc` と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str) -> Result<u32, End>)]
pub fn alloc_empty(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<u32, End> {
    handle_in(api, in_turn(ctx, api, BlockOp::Alloc { flags: MOVEABLE | DDESHARE, bytes: 0 })?)
}

/// 手 `handle` のブロックを `bytes` バイトにする (`GlobalReAlloc(handle, bytes, GMEM_MOVEABLE | GMEM_ZEROINIT)`)。
///
/// # 契約
/// - 拒む: `GlobalReAlloc` の拒むものと、取れないとき (Windows で測っていない) は `End`
/// - 後: 伸縮した後の手。伸びた所は 0 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `GlobalReAlloc` と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Hglobal, u32) -> Result<u32, End>)]
pub fn resize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, Hglobal(handle): Hglobal, bytes: u32) -> Result<u32, End> {
    is_moveable(ctx, api, handle)?;
    handle_in(api, in_turn(ctx, api, BlockOp::ReAlloc { handle, flags: MOVEABLE | ZEROINIT, bytes })?)
}

/// 確保と伸縮の答えの手。
fn handle_in(api: &'static str, handle: u32) -> Result<u32, End> {
    if handle == 0 { Err(unsupported(api, Kernel32Case::StreamBlockUnavailable)) } else { Ok(handle) }
}

/// `GlobalLock` と同じに固定して中身の場所を答える (gdi32 の CreateDIBPatternBrush)。
///
/// # 契約
/// - 拒む: `GlobalLock` と同じ
/// - 後: `GlobalLock`  の返す場所 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `GlobalLock` と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<u32, End>)]
pub fn locked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32) -> Result<u32, End> {
    performed(ctx, "GlobalLock", BlockOp::Lock(handle))
}

/// `GlobalUnlock` と同じに放す (gdi32 の CreateDIBPatternBrush)。
///
/// # 契約
/// - 拒む: `GlobalUnlock` と同じ
/// - 後: `GlobalUnlock` と同じ @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `GlobalUnlock` と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(), End>)]
pub fn unlocked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32) -> Result<(), End> {
    performed(ctx, "GlobalUnlock", BlockOp::Unlock(handle)).map(|_| ())
}

/// ブロックを `GlobalFree` と同じく解放する (流れの Release の fDeleteOnRelease)。
///
/// # 契約
/// - 拒む: ブロックでない手なら `End`
/// - 後: `GlobalFree` と同じに解放する。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<(), End>)]
pub fn free_block(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<(), End> {
    is_moveable(ctx, api, handle)?;
    in_turn(ctx, api, BlockOp::Free(handle)).map(|_| ())
}

