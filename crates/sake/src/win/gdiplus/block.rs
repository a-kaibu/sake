//! GDI+ のメモリの確保 (`GdipAlloc`・`GdipFree`)。
//!
//! Windows は GDI+ だけのヒープから確保し、GDI+ が終わるとヒープごと消す (残ったブロックを返すと落ちる)。渡したブロックを覚えておき、
//! 他のブロックを返す使い方を止める (guest/gdippen.golden)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::DataLength;
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::needs;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;

/// メモリの確保の関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipAlloc", typed gdip_alloc),
    api!(Gdiplus, "GdipFree", typed gdip_free),
];

/// 渡して返されていないブロックと、絵の画素のブロックを全て返す (GDI+ が終わるとき)。
///
/// # 契約
/// - 拒む: [`needs::heap_free`] の拒むもの
/// - 後: 渡したブロックも画素のブロックも無い @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを返す途中で止まる
pub(super) fn free_all(ctx: &mut Ctx<'_, '_, Gdiplus>) -> Result<(), End> {
    while let Some(block) = ctx.dll_mut().blocks.pop_first() {
        needs::heap_free(ctx, block)?;
    }
    while let Some(block) = ctx.dll_mut().pixels.pop_first() {
        needs::heap_free(ctx, block)?;
    }
    Ok(())
}

/// `GdipAlloc(大きさ)`。
///
/// # 契約
/// - 拒む: [`needs::heap_alloc`] の拒むもの
/// - 後: 起きていなければ NULL で、最後のエラーは変えない。確保できなければ NULL で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY。他は 8 の倍数の番地で、大きさは 0 でもよい @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (DataLength,)) -> Result<Reply, End>)]
fn gdip_alloc(ctx: &mut Ctx<'_, '_, Gdiplus>, (size,): (DataLength,)) -> Result<Reply, End> {
    if objects::stopped(ctx).is_some() {
        return Ok(Reply::Return(0));
    }
    let Some(block) = needs::heap_alloc(ctx, size.0, false)? else {
        ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Ok(Reply::Return(0));
    };
    ctx.dll_mut().blocks.insert(block);
    Ok(Reply::Return(block))
}

/// `GdipFree(ブロック)`。
///
/// # 契約
/// - 拒む: GdipAlloc が渡して、まだ返していないブロックでなければ `UnknownBlock`、[`needs::heap_free`] の拒むもの
/// - 後: NULL なら何もしない。他はブロックを返す。最後のエラーは変えない @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn gdip_free(ctx: &mut Ctx<'_, '_, Gdiplus>, (block,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GdipFree";
    if block.get() == 0 {
        return Ok(Status::Ok.reply());
    }
    if !ctx.dll().blocks.contains(&block.get()) {
        return Err(unsupported(API, GdiplusCase::UnknownBlock));
    }
    needs::heap_free(ctx, block.get())?;
    ctx.dll_mut().blocks.remove(&block.get());
    Ok(Status::Ok.reply())
}
