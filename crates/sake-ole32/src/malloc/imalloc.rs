//! IMalloc のメソッド。

use sake::guest::Va;
use sake::win::args::{ComObject, DataLength};
use sake::win::cases::Ole32Case;
use sake::win::api::unsupported;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::end::End;
use super::{MALLOC_REFS, NULL_SIZE, did_of, did_word, free_task_block, resize_task_block, task_block};

/// `this` がこのプロセスの IMalloc かを確かめる。
///
/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 何も返さない @test(sake::guests shmalloc::the_default_host_matches_windows)
pub(super) fn check_malloc(ole32: &Ole32, api: &'static str, this: u32) -> Result<(), End> {
    if is_malloc(ole32.malloc, this) { Ok(()) } else { Err(unsupported(api, Ole32Case::NotMalloc)) }
}

/// `this` が覚えた IMalloc `malloc` か (CoGetMalloc・SHGetMalloc が書いた番地だけを IMalloc の全ての関数が受ける)。
///
/// # 契約
/// - 後: IMalloc を作っていて、その番地が `this` なら真 @kani(ole32_malloc_gate)
pub(super) const fn is_malloc(malloc: Option<u32>, this: u32) -> bool {
    matches!(malloc, Some(malloc) if malloc == this)
}

/// AddRef。
///
/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 1。何も変えない (guest/shmalloc.golden の ref.*) @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn malloc_ref(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::AddRef", this.0)?;
    Ok(Reply::Return(MALLOC_REFS))
}

/// Release。
///
/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 1。IMalloc は消えず何も変えない (guest/shmalloc.golden の ref.release*) @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn malloc_release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::Release", this.0)?;
    Ok(Reply::Return(MALLOC_REFS))
}

/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: [`task_block`] の答え @test(sake::guests guidtext::the_default_host_matches_windows) @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, DataLength)) -> Result<Reply, End>)]
pub(super) fn malloc_alloc(ctx: &mut Ctx<'_, '_, Ole32>, (this, size): (ComObject, DataLength)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::Alloc", this.0)?;
    task_block(ctx, size.0)
}

/// # 契約
/// - 拒む: IMalloc でない、NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: [`resize_task_block`] の答え @test(sake::guests guidtext::the_default_host_matches_windows) @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn malloc_realloc(ctx: &mut Ctx<'_, '_, Ole32>, (this, block, size): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IMalloc::Realloc";
    check_malloc(ctx.dll(), API, this.0)?;
    resize_task_block(ctx, API, block.get(), size.0)
}

/// # 契約
/// - 拒む: IMalloc でない、NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: NULL なら何もしない。他はブロックを解放する。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックでなければヒープは変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn malloc_free(ctx: &mut Ctx<'_, '_, Ole32>, (this, block): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IMalloc::Free";
    check_malloc(ctx.dll(), API, this.0)?;
    free_task_block(ctx, API, block.get())
}

/// # 契約
/// - 拒む: IMalloc でない、NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: NULL は 0xFFFFFFFF、ブロックは頼まれた大きさ。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ヒープは変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn malloc_get_size(ctx: &mut Ctx<'_, '_, Ole32>, (this, block): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IMalloc::GetSize";
    check_malloc(ctx.dll(), API, this.0)?;
    if block.get() == 0 {
        return Ok(Reply::Return(NULL_SIZE));
    }
    let size = ctx.heap_size(block.get()).ok_or(unsupported(API, Ole32Case::NotHeapBlock))?;
    Ok(Reply::Return(size))
}

/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: NULL は -1、プロセスのヒープのブロックは 1、他は 0。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ヒープは変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn malloc_did_alloc(ctx: &mut Ctx<'_, '_, Ole32>, (this, block): (ComObject, Va)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::DidAlloc", this.0)?;
    let ours = block.get() != 0 && ctx.heap_size(block.get()).is_some();
    Ok(Reply::Return(did_word(did_of(block.get(), ours))))
}

/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 何もしない (戻り値の無い関数)。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn malloc_heap_minimize(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::HeapMinimize", this.0)?;
    Ok(Reply::Return(0))
}
