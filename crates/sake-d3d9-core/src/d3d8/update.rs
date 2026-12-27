//! UpdateTexture の計算: 書き換えた所の段ごとの範囲、飛ばす段の数と写し合う段の組、塊の写し。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden・d3d8reset.golden): 写すのは初めの段の書き換えた範囲だけで、細かくない段は範囲の座標を
//! 段の数だけ半分にした (手前の端は切り捨て、奥の端は切り上げ) 所。立方体は面ごとに覚える。元の段が先の段より多ければ、多い分だけ細かい
//! 段を飛ばす。

#[cfg(test)]
mod tests;

use super::image::{Area, Copying, Shape, packing};
use sake_raster::geom::{Point, Rect};
use sake_save::Save;

/// テクスチャの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Layout {
    /// 平ら。
    #[save(1)]
    Flat,
    /// 立方体。
    #[save(2)]
    Cube,
    /// 立体。
    #[save(3)]
    Volume,
}

/// 初めの段の範囲 `part` の、`level` 段の形 `shape` での塊の範囲 (左右はバイト、上下は塊の行)。
///
/// # 契約
/// - 拒む: 並びの無い形式か、収まらなければ `None`
/// - 後: 座標を `level` 回半分にし (手前の端は切り捨て、奥の端は切り上げ)、塊の境へ広げた範囲 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows) @test(sake_d3d9_core::d3d8::update::tests::a_level_keeps_every_changed_pixel) @kani(d3d8_dirty_levels)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[must_use]
pub fn level_part(part: Area, level: u32, shape: Shape) -> Option<Area> {
    let packing = packing(shape.format)?;
    let low = |at: u32| at.checked_shr(level);
    let high = |at: u32, end: u32| Some(at.div_ceil(1u32.checked_shl(level)?).min(end));
    let rect = Rect {
        left: low(part.rect.left)?.checked_div(packing.side)?.checked_mul(packing.bytes)?,
        top: low(part.rect.top)?.checked_div(packing.side)?,
        right: high(part.rect.right, shape.width)?.div_ceil(packing.side).checked_mul(packing.bytes)?,
        bottom: high(part.rect.bottom, shape.height)?.div_ceil(packing.side),
    };
    Some(Area { rect, front: low(part.front)?, back: high(part.back, shape.depth)? })
}

/// 画素 `pixels` の、形 `shape` の `slice` 枚目から後ろのバイトの位置。
///
/// # 契約
/// - 拒む: 並びの無い形式か、収まらなければ `None`
/// - 後: 一枚のバイト数の `slice` 倍 @test(sake::guests d3d8reset::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
fn slice_at(shape: Shape, slice: u32) -> Option<usize> {
    let (pitch, rows) = shape.rows()?;
    usize::try_from(pitch.checked_mul(rows)?.checked_mul(slice)?).ok()
}

/// 写しの元: 画素とその形。
#[derive(Clone, Copy, Debug)]
pub struct Read<'a> {
    /// 画素。
    pub pixels: &'a [u8],
    /// 段の形。
    pub shape: Shape,
}

/// 写し先: 画素とその形。
#[derive(Debug)]
pub struct Written<'a> {
    /// 画素。
    pub pixels: &'a mut [u8],
    /// 段の形。
    pub shape: Shape,
}

/// `from` の塊の範囲 `part` を、`into` の同じ所へ写す。
///
/// # 契約
/// - 拒む: 画素の並びの外へ出れば `None`
/// - 後: 範囲の全ての塊を写し、外は変えない @test(sake_d3d9_core::d3d8::update::tests::only_the_changed_area_is_copied)
/// - 変える: into
/// - 失敗: 変えうる into — 途中の行まで写して止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[must_use]
pub fn copy_area(from: Read<'_>, into: Written<'_>, part: Area) -> Option<()> {
    let pitches = (from.shape.rows()?.0, into.shape.rows()?.0);
    for slice in part.front..part.back {
        let source = from.pixels.get(slice_at(from.shape, slice)?..)?;
        let target = into.pixels.get_mut(slice_at(into.shape, slice)?..)?;
        Copying { from: source, from_pitch: pitches.0, into_pitch: pitches.1, part: part.rect, at: Point { x: part.rect.left, y: part.rect.top } }.onto(target)?;
    }
    Some(())
}

impl Layout {
    /// 資源の種類 (D3DRESOURCETYPE)。
    ///
    /// # 契約
    /// - 後: 平らは 3、立体は 4、立方体は 5 @test(sake_d3d9_core::d3d8::update::tests::each_layout_has_its_resource_number) @test(sake::guests d3d8init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (種類の番号を引くだけ)
    #[must_use]
    pub const fn resource(self) -> u32 {
        match self {
            Layout::Flat => 3,
            Layout::Volume => 4,
            Layout::Cube => 5,
        }
    }
}

/// テクスチャの段の並び。
#[derive(Clone, Debug)]
pub struct Chain {
    /// 種類。
    pub layout: Layout,
    /// 面ごとの段の数。
    pub levels: u32,
    /// 初めの面の段の形 (細かい順)。
    pub shapes: Vec<Shape>,
}

/// 写し合う段の組。番号は面ごとに続けて並べた段の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 元の段の番号 (初めの段が 0)。
    pub level: u32,
    /// 元の位置。
    pub from: usize,
    /// 先の位置。
    pub into: usize,
}

/// 飛ばす元の段の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skip(pub u32);

/// 元と先の段の並び。
#[derive(Clone, Debug)]
pub struct Update {
    /// 元。
    pub source: Chain,
    /// 先。
    pub target: Chain,
}

impl Update {
    /// 元の飛ばす段の数。
    ///
    /// # 契約
    /// - 拒む: 測っていない形の組なら `None`
    /// - 後: 元の段が多い分。種類が同じで、初めの段の大きさか、飛ばした後の初めの段の大きさが同じ平らなテクスチャか、形の全て同じテクスチャの組だけ @test(sake_d3d9_core::d3d8::update::tests::the_finer_levels_of_the_source_are_skipped)
    ///
    /// 篩型で絞らない: 整数を受け取らない (形を比べるだけ)
    #[must_use]
    pub fn skipped(&self) -> Option<Skip> {
        let (from, into) = (&self.source, &self.target);
        let skip = from.levels.saturating_sub(into.levels);
        let size = |shape: &Shape| (shape.width, shape.height, shape.depth);
        let (whole, target) = (size(from.shapes.first()?), size(into.shapes.first()?));
        let start = size(from.shapes.get(usize::try_from(skip).ok()?)?);
        let known = match (from.layout, into.layout) {
            (Layout::Flat, Layout::Flat) => whole == target || start == target,
            (Layout::Cube, Layout::Cube) | (Layout::Volume, Layout::Volume) => whole == target && from.levels == into.levels,
            (Layout::Flat | Layout::Cube | Layout::Volume, _) => false,
        };
        known.then_some(Skip(skip))
    }

    /// 面 `face` の、`skip` 段を飛ばして写し合う段の組。
    ///
    /// # 契約
    /// - 後: 元の `skip` 段目から後ろと先の初めの段からを順に組み、短い方で終わる @test(sake_d3d9_core::d3d8::update::tests::the_finer_levels_of_the_source_are_skipped)
    ///
    /// 篩型で絞らない: 番号はどの値でも (数えるだけ)
    pub fn pairs(&self, Skip(skip): Skip, face: u32) -> impl Iterator<Item = Pair> {
        let (from, into) = (self.source.levels, self.target.levels);
        let at = move |levels: u32, level: u32| usize::try_from(face.saturating_mul(levels).saturating_add(level)).ok();
        (skip..from.min(skip.saturating_add(into))).filter_map(move |level| Some(Pair { level, from: at(from, level)?, into: at(into, level.saturating_sub(skip))? }))
    }
}
