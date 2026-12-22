//! GDI+ の領域 (GpRegion) を作る関数と消す関数。どの関数も最後のエラーを変えない (guest/gdippen.golden)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::objects::{self, whole};
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 領域の関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipCreateRegion", create_region),
    api!(Gdiplus, "GdipCreateRegionRect", create_region_rect),
    api!(Gdiplus, "GdipCreateRegionRectI", create_region_rect_i),
    api!(Gdiplus, "GdipDeleteRegion", delete_region),
];

/// 領域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Region {
    /// 限りの無い領域。
    Everything,
    /// 長方形 (x, y, 幅, 高さ)。作る関数は値を確かめない。
    Rect([Real; 4]),
}

/// ポインタ `rect` の長方形の領域を作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL なら InvalidParameter、他は値を確かめずに持つ領域のポインタを書いて Ok。読み書きできなければ access violation @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va), fn(u32) -> Real) -> Result<Reply, End>)]
fn give_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rect, out): (Va, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if rect.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(words) => objects::give_object(ctx, api, Region::Rect(words.map(real)), out),
        Err(reply) => Ok(reply),
    }
}

/// `GdipCreateRegion(出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は限りの無い領域のポインタを書いて Ok @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn create_region(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, "GdipCreateRegion", Region::Everything, out),
    }
}

/// `GdipCreateRegionRect(長方形, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_rect`] の拒むもの
/// - 後: [`give_rect`] の答え @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn create_region_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, out): (Va, Va)) -> Result<Reply, End> {
    give_rect(ctx, "GdipCreateRegionRect", (rect, out), Real::from_bits)
}

/// `GdipCreateRegionRectI(整数の長方形, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_rect`] の拒むもの
/// - 後: [`give_rect`] の答えで、整数は最も近い REAL に直す @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn create_region_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, out): (Va, Va)) -> Result<Reply, End> {
    give_rect(ctx, "GdipCreateRegionRectI", (rect, out), whole)
}

/// `GdipDeleteRegion(領域)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: 領域が NULL なら InvalidParameter、他は消して Ok @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn delete_region(ctx: &mut Ctx<'_, '_, Gdiplus>, (region,): (u32,)) -> Result<Reply, End> {
    objects::discard_object::<Region>(ctx, "GdipDeleteRegion", region)
}
