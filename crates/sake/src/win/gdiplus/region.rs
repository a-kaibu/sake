//! GDI+ の領域 (GpRegion) を作る・消す・問い合わせる関数。どの関数も最後のエラーを変えない (guest/gdippen.golden、guest/gdipgfx.golden)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::graphics::Graphics;
use crate::win::gdiplus::graphics::page::Page;
use crate::win::gdiplus::objects::{self, whole};
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 領域の関数。
pub static APIS: [Api; 7] = [
    api!(Gdiplus, "GdipCreateRegion", create_region),
    api!(Gdiplus, "GdipCreateRegionRect", create_region_rect),
    api!(Gdiplus, "GdipCreateRegionRectI", create_region_rect_i),
    api!(Gdiplus, "GdipDeleteRegion", delete_region),
    api!(Gdiplus, "GdipGetRegionBounds", get_region_bounds),
    api!(Gdiplus, "GdipGetRegionBoundsI", get_region_bounds_i),
    api!(Gdiplus, "GdipIsEmptyRegion", is_empty_region),
];

/// 限りの無い領域の境の長方形 (-2^22 から 2^22)。
const LIMITS: [Real; 4] = [Real::from_bits(0xca80_0000), Real::from_bits(0xca80_0000), Real::from_bits(0x4b00_0000), Real::from_bits(0x4b00_0000)];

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

/// 問い合わせる領域と、描く先の単位。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 領域か描く先か出力先が NULL なら InvalidParameter @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &str, (u32, u32), Va) -> Result<Result<(Region, Page), Status>, End>)]
fn seen_region(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, (region, graphics): (u32, u32), out: Va) -> Result<Result<(Region, Page), Status>, End> {
    let region = match objects::held_for_output::<Region>(ctx, api, region, out)? {
        Ok(region) => region,
        Err(status) => return Ok(Err(status)),
    };
    Ok(objects::held_object::<Graphics>(ctx, api, graphics)?.map(|graphics| (region, graphics.page)))
}

/// 領域の境の長方形を、`word` で語に直して書く。
///
/// # 契約
/// - 拒む: [`seen_region`] の拒むもの、kome の失敗なら `End`
/// - 後: どれかが NULL なら InvalidParameter、他は、作ったときの長方形 (限りの無い領域なら [`LIMITS`]) を書いて Ok。描く先の単位にはよらない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32, Va), fn(Real) -> u32) -> Result<Reply, End>)]
fn tell_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (region, graphics, out): (u32, u32, Va), word: fn(Real) -> u32) -> Result<Reply, End> {
    let rect = match seen_region(ctx, api, (region, graphics), out)? {
        Ok((Region::Everything, _)) => LIMITS,
        Ok((Region::Rect(rect), _)) => rect,
        Err(status) => return Ok(status.reply()),
    };
    Ok(ctx.write_or_raise(out, rect.map(|value| word(value).to_le_bytes()).as_flattened())?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipIsEmptyRegion(領域, 描く先, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`seen_region`] の拒むもの
/// - 後: どれかが NULL なら InvalidParameter、他は、描く先の単位で塗ると一つも画素が無いかを書いて Ok。限りの無い領域は空でない @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn is_empty_region(ctx: &mut Ctx<'_, '_, Gdiplus>, (region, graphics, out): (u32, u32, Va)) -> Result<Reply, End> {
    let (region, page) = match seen_region(ctx, "GdipIsEmptyRegion", (region, graphics), out)? {
        Ok(seen) => seen,
        Err(status) => return Ok(status.reply()),
    };
    let empty = match region {
        Region::Everything => false,
        Region::Rect(rect) => page.misses(rect),
    };
    Ok(ctx.write_or_raise(out, &u32::from(empty).to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetRegionBounds(領域, 描く先, 長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_bounds`] の拒むもの
/// - 後: [`tell_bounds`] の答えで、REAL の値 @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_region_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, (region, graphics, out): (u32, u32, Va)) -> Result<Reply, End> {
    tell_bounds(ctx, "GdipGetRegionBounds", (region, graphics, out), Real::bits)
}

/// `GdipGetRegionBoundsI(領域, 描く先, 整数の長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_bounds`] の拒むもの
/// - 後: [`tell_bounds`] の答えで、値をそれぞれ [`Real::to_int`] で丸めた整数 @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_region_bounds_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (region, graphics, out): (u32, u32, Va)) -> Result<Reply, End> {
    tell_bounds(ctx, "GdipGetRegionBoundsI", (region, graphics, out), Real::to_int)
}
