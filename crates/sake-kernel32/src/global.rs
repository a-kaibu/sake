//! Global と Local のメモリの API。手とブロックの規則は `sake_kernel32_core::memory::heaps::global` にある。
//!
//! 確保・伸縮・大きさ・解放は、他のスレッドがプロセスのヒープの錠を持つなら、空くまで待ってから呼び直す。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags, Hglobal};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::heap::with_blocks;
use sake::win::portable::ByteSize;
use sake_kernel32_core::memory::heaps::global::Blocks;
use sake_kernel32_core::memory::moveable::{Asked, DDESHARE, Family, MOVEABLE, ZEROINIT};
use sake::win::step::{Answer, Halt};

pub use sake_kernel32_core::memory::heaps::global::Contents;

/// Global と Local のメモリの関数。
pub static APIS: [Api; 16] = [
    api!(Kernel32, "GlobalAlloc", portable global_alloc),
    api!(Kernel32, "GlobalReAlloc", global_re_alloc),
    api!(Kernel32, "GlobalLock", portable global_lock),
    api!(Kernel32, "GlobalUnlock", portable global_unlock),
    api!(Kernel32, "GlobalHandle", global_handle),
    api!(Kernel32, "GlobalSize", portable global_size),
    api!(Kernel32, "GlobalFlags", portable global_flags),
    api!(Kernel32, "GlobalFree", portable global_free),
    api!(Kernel32, "LocalAlloc", portable local_alloc),
    api!(Kernel32, "LocalReAlloc", local_re_alloc),
    api!(Kernel32, "LocalLock", local_lock),
    api!(Kernel32, "LocalUnlock", local_unlock),
    api!(Kernel32, "LocalHandle", local_handle),
    api!(Kernel32, "LocalSize", portable local_size),
    api!(Kernel32, "LocalFlags", local_flags),
    api!(Kernel32, "LocalFree", portable local_free),
];

/// ERROR_DISCARDED
/// ヒープの錠を待たずに済めば、`act` の答えを返す。
fn served(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, act: impl FnOnce(&mut Blocks<'_>) -> Result<Answer, Halt>) -> Result<Reply, End> {
    let answer = with_blocks(ctx, api, act)?;
    crate::heap::answered(ctx, answer)
}

/// [`served`] の前に、他のスレッドが持つプロセスのヒープの錠を待つ。
fn serialized(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, act: impl FnOnce(&mut Blocks<'_>) -> Result<Answer, Halt>) -> Result<Reply, End> {
    if let Some(reply) = crate::heap::serial::serialized_process(ctx)? {
        return Ok(reply);
    }
    served(ctx, api, act)
}

fn alloc(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, asked: Asked) -> Result<Reply, End> {
    serialized(ctx, family.name("GlobalAlloc", "LocalAlloc"), |blocks| blocks.alloc(family, asked))
}

fn re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32, asked: Asked) -> Result<Reply, End> {
    serialized(ctx, family.name("GlobalReAlloc", "LocalReAlloc"), |blocks| blocks.re_alloc(family, handle, asked))
}

fn lock(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    served(ctx, family.name("GlobalLock", "LocalLock"), |blocks| blocks.lock(handle))
}

fn unlock(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    served(ctx, family.name("GlobalUnlock", "LocalUnlock"), |blocks| blocks.unlock(family, handle))
}

fn handle_of(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, pointer: u32) -> Result<Reply, End> {
    served(ctx, family.name("GlobalHandle", "LocalHandle"), |blocks| blocks.handle_of(pointer))
}

fn size(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    serialized(ctx, family.name("GlobalSize", "LocalSize"), |blocks| blocks.size(handle))
}

fn flags(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    served(ctx, family.name("GlobalFlags", "LocalFlags"), |blocks| blocks.flags(family, handle))
}

fn free(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    serialized(ctx, family.name("GlobalFree", "LocalFree"), |blocks| blocks.free(handle))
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
/// - 失敗: 変えうる ctx — [`alloc`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<(u32, u32)>, End>)]
pub fn alloc_moveable(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, bytes: u32) -> Result<Option<(u32, u32)>, End> {
    match alloc(ctx, Family::Global, Asked { flags: MOVEABLE, bytes })? {
        Reply::Return(0) => Ok(None),
        Reply::Return(handle) => block_contents(ctx, api, handle).map(|(at, _)| Some((handle, at))),
        Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_) => Err(sake::win::state("GlobalAlloc の答え")),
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
/// - 拒む: [`alloc`] の拒むものと、取れないときは `End`
/// - 後: 捨てた印の付いた、DDE の共有の印のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`alloc`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str) -> Result<u32, End>)]
pub fn alloc_empty(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<u32, End> {
    handle_in(api, alloc(ctx, Family::Global, Asked { flags: MOVEABLE | DDESHARE, bytes: 0 })?)
}

/// 手 `handle` のブロックを `bytes` バイトにする (`GlobalReAlloc(handle, bytes, GMEM_MOVEABLE | GMEM_ZEROINIT)`)。
///
/// # 契約
/// - 拒む: [`re_alloc`] の拒むものと、取れないとき (Windows で測っていない) は `End`
/// - 後: 伸縮した後の手。伸びた所は 0 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`re_alloc`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Hglobal, u32) -> Result<u32, End>)]
pub fn resize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, Hglobal(handle): Hglobal, bytes: u32) -> Result<u32, End> {
    is_moveable(ctx, api, handle)?;
    handle_in(api, re_alloc(ctx, Family::Global, handle, Asked { flags: MOVEABLE | ZEROINIT, bytes })?)
}

/// 確保と伸縮の答えの手。
fn handle_in(api: &'static str, reply: Reply) -> Result<u32, End> {
    match reply {
        Reply::Return(0) => Err(unsupported(api, Kernel32Case::StreamBlockUnavailable)),
        Reply::Return(handle) => Ok(handle),
        Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_) => {
            Err(sake::win::state("ブロックの確保が手でない答えを返した"))
        }
    }
}

/// `GlobalLock` と同じに固定して中身の場所を答える (gdi32 の CreateDIBPatternBrush)。
///
/// # 契約
/// - 拒む: [`lock`] と同じ
/// - 後: [`lock`] (Global の組) の返す場所 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`lock`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<u32, End>)]
pub fn locked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32) -> Result<u32, End> {
    let Reply::Return(at) = lock(ctx, Family::Global, handle)? else { return Err(sake::win::state("GlobalLock の答え")) };
    Ok(at)
}

/// `GlobalUnlock` と同じに放す (gdi32 の CreateDIBPatternBrush)。
///
/// # 契約
/// - 拒む: [`unlock`] と同じ
/// - 後: [`unlock`] (Global の組) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`unlock`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(), End>)]
pub fn unlocked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32) -> Result<(), End> {
    unlock(ctx, Family::Global, handle).map(|_| ())
}

/// ブロックを `GlobalFree` と同じく解放する (流れの Release の fDeleteOnRelease)。
///
/// # 契約
/// - 拒む: ブロックでない手と、他のスレッドが錠を持つヒープなら `End`
/// - 後: [`free`] と同じに解放する。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<(), End>)]
pub fn free_block(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<(), End> {
    is_moveable(ctx, api, handle)?;
    match free(ctx, Family::Global, handle)? {
        Reply::Return(_) => Ok(()),
        Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_) => {
            Err(unsupported(api, Kernel32Case::HeapLockedByOther))
        }
    }
}

/// [`alloc`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, ByteSize)) -> Result<Reply, End>)]
fn global_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, bytes): (Flags, ByteSize)) -> Result<Reply, End> {
    alloc(ctx, Family::Global, Asked { flags: flags.0, bytes: bytes.0 })
}

/// [`alloc`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, ByteSize)) -> Result<Reply, End>)]
fn local_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, bytes): (Flags, ByteSize)) -> Result<Reply, End> {
    alloc(ctx, Family::Local, Asked { flags: flags.0, bytes: bytes.0 })
}

/// [`re_alloc`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal, DataLength, Flags)) -> Result<Reply, End>)]
fn global_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, bytes, flags): (Hglobal, DataLength, Flags)) -> Result<Reply, End> {
    re_alloc(ctx, Family::Global, handle.0, Asked { flags: flags.0, bytes: bytes.0 })
}

/// [`re_alloc`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal, DataLength, Flags)) -> Result<Reply, End>)]
fn local_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, bytes, flags): (Hglobal, DataLength, Flags)) -> Result<Reply, End> {
    re_alloc(ctx, Family::Local, handle.0, Asked { flags: flags.0, bytes: bytes.0 })
}

/// [`lock`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn global_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    lock(ctx, Family::Global, handle.0)
}

/// [`lock`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn local_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    lock(ctx, Family::Local, handle.0)
}

/// [`unlock`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn global_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    unlock(ctx, Family::Global, handle.0)
}

/// [`unlock`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn local_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    unlock(ctx, Family::Local, handle.0)
}

/// [`handle_of`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn global_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (pointer,): (Va,)) -> Result<Reply, End> {
    handle_of(ctx, Family::Global, pointer.get())
}

/// [`handle_of`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn local_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (pointer,): (Va,)) -> Result<Reply, End> {
    handle_of(ctx, Family::Local, pointer.get())
}

/// [`size`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn global_size(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    size(ctx, Family::Global, handle.0)
}

/// [`size`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn local_size(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    size(ctx, Family::Local, handle.0)
}

/// [`flags`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn global_flags(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    flags(ctx, Family::Global, handle.0)
}

/// [`flags`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn local_flags(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    flags(ctx, Family::Local, handle.0)
}

/// [`free`] (Global の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn global_free(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    free(ctx, Family::Global, handle.0)
}

/// [`free`] (Local の組)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
fn local_free(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Hglobal,)) -> Result<Reply, End> {
    free(ctx, Family::Local, handle.0)
}
