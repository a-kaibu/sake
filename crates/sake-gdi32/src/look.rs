//! user32 のコントロールの絵: 塗り・点・文字の順の並び ([`Op`]) を DC に描く。並びは user32 の `control::look` が決める。

use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;

use super::draw::{PATCOPY, Target, copy_bitmap, draw_target, fill, paint};
use super::surface::{Area, Region, Rgb, from_raw, to_raw};
pub use super::text::draw::Smoothing;
use super::text::draw::{label, label_size};
use super::colorref::ColorRef;
pub use super::sprite::{Picture, Sliced};
use super::{Brush, Gdi, Hgdi};

/// 描くもの一つ (座標は DC の論理の座標)。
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
    /// 左上の点から、ビットマップの全体をそのまま写す。
    Bitmap((i64, i64), Hgdi),
    /// 左上の点と、文字のバイトと、色と、画素の決め方。背景は塗らない。
    Text((i64, i64), Vec<u8>, Rgb, Smoothing),
    /// 矩形を、視覚スタイルの不透明な色で塗る (画素の上の 8 ビットは 0xFF)。
    Opaque(Area, Rgb),
    /// 左上の点から重ねる絵。
    Picture((i64, i64), Picture),
    /// 矩形の幅に合わせ、薄めて重ねる絵。
    Sliced(Area, Sliced),
    /// これより後の全てを、矩形の中だけに描く。
    Within(Area),
}

/// 文字列の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSize {
    /// 幅 (文字の進みの和)。
    pub width: i64,
    /// 行の高さ (tmHeight)。
    pub height: i64,
    /// 行の上の高さ (tmAscent)。
    pub ascent: i64,
}

/// user32 のコントロールを描く関数の名前 (扱わない使い方の報告)。
pub const API: &str = "ControlProc";

/// DC `dc` の選んだフォントでの、文字列 `text` の寸法。
///
/// # 契約
/// - 拒む: [`label_size`] の拒むものなら `End`
/// - 後: 幅と、行の高さと、行の上の高さ @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
pub fn text_size(gdi: &Gdi, dc: u32, text: &[u8]) -> Result<TextSize, End> {
    let (width, height, ascent) = label_size(gdi, API, dc, text)?;
    Ok(TextSize { width, height, ascent })
}

/// DC `dc` の描く面の、矩形 `within` があればその中だけを切り抜いたもの。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒むものなら `End`
/// - 後: 切り抜きが、DC のものと矩形の重なり @test(sake::wizard drawpanel_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, Option<Area>) -> Result<Target, End>)]
fn target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, within: Option<Area>) -> Result<Target, End> {
    let mut target = draw_target(ctx, api, dc)?;
    if let Some(within) = within {
        target.clip = target.clip.intersect_region(&Region::rect(within));
    }
    Ok(target)
}

/// DC `dc` の論理の矩形 (左・上・右・下) の、描く面の矩形 ([`draw`] の並びの座標)。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒むものなら `End`
/// - 後: 二つの隅を [`crate::mapping::Shift::points`] で写した矩形 @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 座標はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, [i32; 4]) -> Result<Area, End>)]
pub fn device(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, [left, top, right, bottom]: [i32; 4]) -> Result<Area, End> {
    let target = draw_target(ctx, api, dc)?;
    let [(left, top), (right, bottom)] = target.dc.shift(api)?.points([(left, top), (right, bottom)]);
    Ok(Area { left, top, right, bottom })
}

/// 関数 `api` のために、DC `dc` に `ops` を順に描く。
///
/// # 契約
/// - 拒む: DC でない、ブラシでないハンドル、[`label`]・[`fill`]・[`super::sprite::lay`]・[`super::sprite::flat`] の拒むものなら `End`
/// - 後: 並びの順に、DC の切り抜きの中だけを描く @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
/// - 順序: 並びの順
///
/// 篩型で絞らない: 番地や語はどの値でも (切り抜くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, &[Op]) -> Result<(), End>)]
pub fn draw(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, ops: &[Op]) -> Result<(), End> {
    let mut within = None;
    for op in ops {
        match op {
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
            Op::Opaque(area, color) => {
                let target = target(ctx, api, dc, within)?;
                super::sprite::flat(ctx, api, &target, *area, *color)?;
            }
            Op::Picture(at, picture) => {
                let target = target(ctx, api, dc, within)?;
                super::sprite::lay(ctx, api, &target, *at, *picture)?;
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

/// 矩形 `area` の枠 (幅 1) の、x + y が奇数の画素と色 `mask` の排他的論理和をとる。
///
/// # 契約
/// - 拒む: 色にできない画素の面、画素を読み書きできなければ `End`
/// - 後: 枠の奇数の画素の色だけが `mask` との排他的論理和になり、他は変わらない @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の辺を書いた後で止まる
pub(super) fn dots(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, mask: Rgb) -> Result<(), End> {
    for edge in edges(area) {
        for part in target.clip.intersect_region(&Region::rect(edge)).areas() {
            exclusive_or(ctx, api, target, *part, mask, |x, y| x.wrapping_add(y) & 1 != 0)?;
        }
    }
    Ok(())
}

/// 切り抜いた矩形 `part` の、`chosen` の選ぶ画素と色 `mask` の排他的論理和をとる。
///
/// # 契約
/// - 拒む: 色にできない画素の面、画素を読み書きできなければ `End`
/// - 後: `chosen` の選ぶ画素の色だけが `mask` との排他的論理和になり、他は変わらない @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
///
/// 篩型で絞らない: 画素の選び方と色はどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, Rgb, C) -> Result<(), End>)]
fn exclusive_or<C: Fn(u32, u32) -> bool>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, part: Area, mask: Rgb, chosen: C) -> Result<(), End> {
    let refuse = || unsupported(api, Gdi32Case::DibEmptyColorTable);
    let depth = target.pixels.layout().depth();
    paint(ctx, &target.pixels, part, |x, y, old| {
        if !chosen(x, y) {
            return Ok(old);
        }
        let Rgb { red, green, blue } = from_raw(old, depth, target.pixels.palette()).ok_or_else(refuse)?;
        to_raw(Rgb { red: red ^ mask.red, green: green ^ mask.green, blue: blue ^ mask.blue }, depth, target.pixels.palette()).ok_or_else(refuse)
    })
}

/// 矩形の幅 1 の枠を、重ならない四つの辺に分ける。
///
/// # 契約
/// - 後: 上の辺・下の辺 (幅の全体) と、その間の左の辺・右の辺 @kani(gdi_look_edges_do_not_overlap)
///
/// 篩型で絞らない: 座標はどの値でも (端で止まる足し算)
#[must_use]
pub const fn edges(area: Area) -> [Area; 4] {
    let Area { left, top, right, bottom } = area;
    let (inner_top, inner_bottom) = (top.saturating_add(1), bottom.saturating_sub(1));
    [
        Area { left, top, right, bottom: inner_top },
        Area { left, top: inner_top, right: left.saturating_add(1), bottom: inner_bottom },
        Area { left: right.saturating_sub(1), top: inner_top, right, bottom: inner_bottom },
        Area { left, top: inner_bottom, right, bottom },
    ]
}
