//! user32 のコントロールの絵: 塗り・点・文字の順の並び ([`Op`]) を DC に描く。並びは user32 の `control::look` が決める。

use sake_gdi32_core::measures::inverted;
use crate::mapping::Mapped as _;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake_geom::Point;

use super::draw::{PATCOPY, Target, copy_bitmap, dc_ref_of, draw_target, fill, paint};
use super::surface::{Area, Region, Rgb, from_raw, to_raw};
pub use super::text::draw::{Smoothing, segment_out};
pub use sake_gdi32_core::textdraw::Segment;
use super::text::draw::{label, label_size};
use super::colorref::ColorRef;
pub use super::sprite::{Picture, Sliced};
use super::{Brush, Gdi, Hgdi};

/// 描くもの一つ (座標は DC の装置の座標)。
#[derive(Debug, PartialEq, Eq)]
pub enum Op {
    /// 矩形を色で塗る。
    Fill(Area, Rgb),
    /// 矩形をブラシのハンドルで塗る。
    Brush(Area, Hgdi),
    /// フォーカスの点線の矩形 (幅 1 の枠の、x + y が奇数の画素と、色の排他的論理和)。
    Dots(Area, Rgb),
    /// 矩形の画素の色の反転 (キャレット)。
    Invert(Area),
    /// 矩形の、x + y が奇数の画素だけを色で塗る (市松)。
    Checker(Area, Rgb),
    /// 左上の点から、ビットマップの全体をそのまま写す。
    Bitmap((i64, i64), Hgdi),
    /// 左上の点と、文字のバイトと、色と、画素の決め方。背景は塗らない。
    Text((i64, i64), Vec<u8>, Rgb, Smoothing),
    /// 矩形を、視覚スタイルの不透明な色で塗る (画素の上の 8 ビットは 0xFF)。
    Opaque(Area, Rgb),
    /// 矩形の左上から、高さを矩形に合わせて重ねる絵 (幅は絵の幅)。
    Picture(Area, Picture),
    /// 矩形の幅に合わせ、薄めて重ねる絵。
    Sliced(Area, Sliced),
    /// 矩形の画素に、不透明度を先に掛けた 0xAARRGGBB の画素を重ねる (32 ビットの面)。
    Veil(Area, u32),
    /// これより後の全てを、矩形の中だけに描く。
    Within(Area),
}

impl Op {
    /// DC の装置の座標に `by` を足して面の座標にしたもの ([`Target::by`]。親の面を借りる子の DC のため)。
    fn on_surface(&self, by: sake_raster::geom::Point<i32>) -> Op {
        let across = Point { x: i64::from(by.x), y: i64::from(by.y) };
        match self {
            Op::Fill(area, color) => Op::Fill(area.shift(across), *color),
            Op::Brush(area, brush) => Op::Brush(area.shift(across), *brush),
            Op::Dots(area, color) => Op::Dots(area.shift(across), *color),
            Op::Invert(area) => Op::Invert(area.shift(across)),
            Op::Checker(area, color) => Op::Checker(area.shift(across), *color),
            Op::Bitmap(at, bitmap) => Op::Bitmap(moved_pair(*at, by), *bitmap),
            Op::Text(at, text, color, smoothing) => Op::Text(moved_pair(*at, by), text.clone(), *color, *smoothing),
            Op::Opaque(area, color) => Op::Opaque(area.shift(across), *color),
            Op::Picture(area, picture) => Op::Picture(area.shift(across), *picture),
            Op::Sliced(area, sliced) => Op::Sliced(area.shift(across), *sliced),
            Op::Veil(area, pixel) => Op::Veil(area.shift(across), *pixel),
            Op::Within(area) => Op::Within(area.shift(across)),
        }
    }
}

/// 組の点の [`moved`]。
fn moved_pair((x, y): (i64, i64), by: sake_raster::geom::Point<i32>) -> (i64, i64) {
    let Point { x, y } = moved(Point { x, y }, by);
    (x, y)
}

pub use sake_gdi32_core::look::{TextSize, edges};
use sake_gdi32_core::look::{dotted, moved};

/// user32 のコントロールを描く関数の名前 (扱わない使い方の報告)。
pub const API: &str = "ControlProc";

/// DC `dc` の選んだフォントでの、文字列 `text` の寸法。
///
/// # 契約
/// - 拒む: [`label_size`] の拒むものなら `End`
/// - 後: 幅と、行の高さと、行の上の高さ @test(sake::guests dxmenu::the_default_host_matches_windows)
pub fn text_size(gdi: &Gdi, dc: u32, text: &[u8]) -> Result<TextSize, End> {
    let (width, height, ascent) = label_size(gdi, API, dc, text)?;
    Ok(TextSize { width, height, ascent })
}

/// DC `dc` の描く面の、矩形 `within` があればその中だけを切り抜いたもの。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒むものなら `End`
/// - 後: 切り抜きが、DC のものと矩形の重なり @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, Option<Area>) -> Result<Target, End>)]
fn target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, within: Option<Area>) -> Result<Target, End> {
    let mut target = draw_target(ctx, api, dc)?;
    if let Some(within) = within {
        target.clip = target.clip.intersect_region(&Region::rect(within));
    }
    Ok(target)
}

/// DC `dc` の論理の矩形 (左・上・右・下) の、DC の装置の矩形 ([`draw`] の並びの座標)。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒むものなら `End`
/// - 後: 二つの隅を [`crate::mapping::Shift::area`] で写した矩形 @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, [i32; 4]) -> Result<Area, End>)]
pub fn device(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, rect: [i32; 4]) -> Result<Area, End> {
    draw_target(ctx, api, dc)?;
    Ok(dc_ref_of(ctx.dll(), api, dc)?.shift(api)?.area(rect))
}

/// 関数 `api` のために、DC `dc` に `ops` を順に描く。
///
/// # 契約
/// - 拒む: DC でない、ブラシでないハンドル、[`label`]・[`fill`]・[`super::sprite::lay`]・[`super::sprite::flat`] の拒むものなら `End`
/// - 後: 並びの順に、DC の切り抜きの中だけを描く @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
/// - 順序: 並びの順
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, &[Op]) -> Result<(), End>)]
pub fn draw(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, ops: &[Op]) -> Result<(), End> {
    let mut within = None;
    for op in ops {
        let by = draw_target(ctx, api, dc)?.by;
        match &op.on_surface(by) {
            Op::Within(area) => within = Some(*area),
            Op::Fill(area, color) => {
                let target = target(ctx, api, dc, within)?;
                fill(ctx, api, &target, *area, Brush::Solid(ColorRef::of(*color)), PATCOPY)?;
            }
            Op::Brush(area, brush) => {
                let target = target(ctx, api, dc, within)?;
                let brush = ctx.dll().brush_on(&target.dc, *brush).ok_or(unsupported(api, Gdi32Case::ClassBrushNotBrush))?;
                fill(ctx, api, &target, *area, brush, PATCOPY)?;
            }
            Op::Dots(area, mask) => {
                let target = target(ctx, api, dc, within)?;
                dots(ctx, api, &target, *area, *mask)?;
            }
            Op::Checker(area, color) => {
                let target = target(ctx, api, dc, within)?;
                checker(ctx, api, &target, *area, *color)?;
            }
            Op::Opaque(area, color) => {
                let target = target(ctx, api, dc, within)?;
                super::sprite::flat(ctx, api, &target, *area, *color)?;
            }
            Op::Veil(area, pixel) => {
                let target = target(ctx, api, dc, within)?;
                super::sprite::veil(ctx, api, &target, *area, *pixel)?;
            }
            Op::Picture(area, picture) => {
                let target = target(ctx, api, dc, within)?;
                super::sprite::lay(ctx, api, &target, *area, *picture)?;
            }
            Op::Sliced(area, sliced) => {
                let target = target(ctx, api, dc, within)?;
                super::sprite::slice(ctx, api, &target, *area, *sliced)?;
            }
            Op::Invert(area) => {
                let target = draw_target(ctx, api, dc)?;
                for part in target.clip.intersect(*area).areas() {
                    exclusive_or(ctx, api, &target, *part, Rgb { red: 0xFF, green: 0xFF, blue: 0xFF }, |_, _| true)?;
                }
            }
            Op::Bitmap(at, bitmap) => copy_bitmap(ctx, api, dc, *at, *bitmap)?,
            Op::Text(at, text, color, smoothing) => {
                let target = target(ctx, api, dc, within)?;
                label(ctx, api, dc, &target, *at, text, (*color, *smoothing))?;
            }
        }
    }
    Ok(())
}

/// 矩形 `area` の、x + y が奇数の画素を色 `color` にする。
///
/// # 契約
/// - 拒む: 色にできない画素の面、画素を読み書きできなければ `End`
/// - 後: 矩形の奇数の画素だけが `color` になり、他は変わらない @test(sake::guests drawframe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の矩形を書いた後で止まる
fn checker(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, color: Rgb) -> Result<(), End> {
    let refuse = || unsupported(api, Gdi32Case::DibEmptyColorTable);
    let depth = target.pixels.layout().depth();
    for part in target.clip.intersect(area).areas() {
        let by = target.by;
        paint(ctx, &target.pixels, *part, |x, y, old| {
            if !dotted(Point { x, y }, by) {
                return Ok(old);
            }
            to_raw(color, depth, target.pixels.palette()).ok_or_else(refuse)
        })?;
    }
    Ok(())
}

/// 矩形 `area` の枠 (幅 1) の、x + y が奇数の画素と色 `mask` の排他的論理和をとる。
///
/// # 契約
/// - 拒む: 色にできない画素の面、画素を読み書きできなければ `End`
/// - 後: 枠の奇数の画素の色だけが `mask` との排他的論理和になり、他は変わらない @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の辺を書いた後で止まる
pub(super) fn dots(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, mask: Rgb) -> Result<(), End> {
    for edge in edges(area) {
        for part in target.clip.intersect_region(&Region::rect(edge)).areas() {
            let by = target.by;
            exclusive_or(ctx, api, target, *part, mask, move |x, y| dotted(Point { x, y }, by))?;
        }
    }
    Ok(())
}

/// 切り抜いた矩形 `part` の、`chosen` の選ぶ画素と色 `mask` の排他的論理和をとる。
///
/// # 契約
/// - 拒む: 色にできない画素の面、画素を読み書きできなければ `End`
/// - 後: `chosen` の選ぶ画素の色だけが `mask` との排他的論理和になり、他は変わらない @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, Rgb, C) -> Result<(), End>)]
fn exclusive_or<C: Fn(u32, u32) -> bool>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, part: Area, mask: Rgb, chosen: C) -> Result<(), End> {
    let refuse = || unsupported(api, Gdi32Case::DibEmptyColorTable);
    let depth = target.pixels.layout().depth();
    paint(ctx, &target.pixels, part, |x, y, old| {
        if !chosen(x, y) {
            return Ok(old);
        }
        let Rgb { red, green, blue } = from_raw(old, depth, target.pixels.palette()).ok_or_else(refuse)?;
        to_raw(inverted(Rgb { red, green, blue }, mask), depth, target.pixels.palette()).ok_or_else(refuse)
    })
}

