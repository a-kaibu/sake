//! GDI+ の領域 (GpRegion) を作る・消す・問い合わせる関数。どの関数も最後のエラーを変えない (guest/gdippen.golden、guest/gdipgfx.golden)。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::GdiplusCase;
use sake::win::args::{GpGraphics, GpRegion};
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use crate::graphics::Graphics;
use sake_gdiplus_rules::page::Page;
use crate::objects::{self, whole};
use sake_vector::real::Real;
use crate::status::{Answer, Status};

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
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Region {
    /// 限りの無い領域。
    #[save(1)]
    Everything,
    /// 長方形 (x, y, 幅, 高さ)。作る関数は値を確かめない。
    #[save(2)]
    Rect(#[save(1)] [Real; 4]),
    /// 長方形 (x, y, 幅, 高さ) を合わせた所。一つも無ければ空。
    #[save(3)]
    Rects(#[save(1)] Vec<[Real; 4]>),
}

/// 長方形 `rects` を全て含む長方形。一つも無ければ全て 0。
///
/// # 契約
/// - 後: 左上の最も小さい所から、右下の最も大きい所まで @test(sake::guests gdiprange::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも
fn bounding(rects: &[[Real; 4]]) -> [Real; 4] {
    let mut rects = rects.iter();
    let Some(&[x, y, width, height]) = rects.next() else { return [Real::ZERO; 4] };
    if rects.len() == 0 {
        return [x, y, width, height];
    }
    let (mut left, mut top, mut right, mut bottom) = (x, y, x + width, y + height);
    for &[x, y, width, height] in rects {
        (left, top) = (left.smaller(x), top.smaller(y));
        (right, bottom) = (right.larger(x + width), bottom.larger(y + height));
    }
    [left, top, right - left, bottom - top]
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
    if let Some(status) = objects::refused_pointers(ctx, &[out, rect]) {
        return Ok(status.reply());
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpRegion,)) -> Result<Reply, End>)]
fn delete_region(ctx: &mut Ctx<'_, '_, Gdiplus>, (region,): (GpRegion,)) -> Result<Reply, End> {
    objects::discard_object::<Region>(ctx, "GdipDeleteRegion", region.0)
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
fn seen_region(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, (region, graphics): (u32, u32), out: Va) -> Result<Result<(Region, Page), Status>, End> {
    let region = match objects::held_for_output::<Region>(ctx, api, region, out)? {
        Ok(region) => region,
        Err(status) => return Ok(Err(status)),
    };
    let graphics = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(graphics) => graphics,
        Err(status) => return Ok(Err(status)),
    };
    if !graphics.placing().is_identity() {
        return Err(unsupported(api, GdiplusCase::TransformedDrawing));
    }
    Ok(Ok((region, graphics.page)))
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
        Ok((Region::Rects(rects), _)) => bounding(&rects),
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpRegion, GpGraphics, Va)) -> Result<Reply, End>)]
fn is_empty_region(ctx: &mut Ctx<'_, '_, Gdiplus>, (region, graphics, out): (GpRegion, GpGraphics, Va)) -> Result<Reply, End> {
    let (region, page) = match seen_region(ctx, "GdipIsEmptyRegion", (region.0, graphics.0), out)? {
        Ok(seen) => seen,
        Err(status) => return Ok(status.reply()),
    };
    let empty = match region {
        Region::Everything => false,
        Region::Rect(rect) => page.misses(rect),
        Region::Rects(rects) => rects.into_iter().all(|rect| page.misses(rect)),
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpRegion, GpGraphics, Va)) -> Result<Reply, End>)]
fn get_region_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, (region, graphics, out): (GpRegion, GpGraphics, Va)) -> Result<Reply, End> {
    tell_bounds(ctx, "GdipGetRegionBounds", (region.0, graphics.0, out), Real::bits)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpRegion, GpGraphics, Va)) -> Result<Reply, End>)]
fn get_region_bounds_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (region, graphics, out): (GpRegion, GpGraphics, Va)) -> Result<Reply, End> {
    tell_bounds(ctx, "GdipGetRegionBoundsI", (region.0, graphics.0, out), Real::to_int)
}
