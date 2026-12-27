//! 塗る長方形から、塗る画素と、画素の中で塗る標本の数を決める規則。

#[cfg(kani)]
mod proofs;

use sake_geom::Size;
use std::ops::Range;

use crate::paint::mix::low_word;

use sake_raster::division::{ceil_div, floor_div};
use crate::clip::Block;
use crate::grid::first_pixel;
use crate::paint::brush::Stretch;
use crate::paint::cover::Cover;
use sake_vector::real::Real;

/// 受け取る大きさの最大 (2^30)。
const MOST: Real = Real::from_bits(0x4e80_0000);
/// 画素の中の位置の細かさ (16)。
const FINE: Real = Real::from_bits(0x4180_0000);
/// 見える長方形の、右と下の端の下の境 (-1)。この値は見えない。
const HIDDEN: Real = Real::from_bits(0xbf80_0000);
/// 縁を滑らかにしない番号 (SmoothingModeNone)。
pub const ROUGH: u32 = 3;
/// 縦を 4 個の標本で滑らかにする番号 (SmoothingModeAntiAlias8x4)。
const SMOOTH_FOUR: u32 = 4;

/// 一つの向きの標本の範囲。標本は、画素ごとに `per` 個ずつ、画素の前から並ぶ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Samples {
    /// 始めの標本。
    pub start: i32,
    /// 終わりの次の標本。
    pub end: i32,
    /// 画素の標本の数 (1、4、8)。
    pub per: i32,
}

impl Samples {
    /// `from` から `to` までの塗りの標本。一画素に `per` 個。
    ///
    /// # 契約
    /// - 後: 一画素に一つなら、[`first_pixel`] の `from` から `to` まで。他は、両端を 1/256 画素の一番近い位置から 1/16 画素へ切り上げ、小さい順に並べ、画素の前の半分だけずらした標本 @test(sake::guests gdipfill::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    fn between(from: Real, to: Real, per: i32) -> Samples {
        if per == 1 {
            return Samples { start: first_pixel(from), end: first_pixel(to), per };
        }
        let (a, b) = (first_pixel(from * FINE), first_pixel(to * FINE));
        Samples { start: sample_from(a.min(b), per), end: sample_from(a.max(b), per), per }
    }

    /// 画素 `at` の中の、範囲に入る標本の数。
    ///
    /// # 契約
    /// - 後: 0 から `per` までの数 @kani(gdiplus_covered_samples)
    ///
    /// 篩型で絞らない: 範囲は Kani が全ての値で確かめる
    #[must_use]
    pub fn count(self, at: u32) -> u32 {
        let first = i64::from(at).wrapping_mul(i64::from(self.per));
        let last = first.wrapping_add(i64::from(self.per)).min(i64::from(self.end));
        low_word(last.wrapping_sub(first.max(i64::from(self.start))).max(0).unsigned_abs())
    }

    /// 長さ `length` の中の、標本が範囲に入る画素。
    ///
    /// # 契約
    /// - 後: [`Samples::count`] が 0 でない、`length` より小さい画素の全て @kani(gdiplus_covered_samples)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn pixels(self, length: u32) -> Range<u32> {
        if self.start >= self.end {
            return 0..0;
        }
        let inside = |pixel: i32| pixel.max(0).unsigned_abs().min(length);
        inside(floor_div(self.start, self.per))..inside(ceil_div(self.end, self.per))
    }
}

/// 1/16 画素の位置 `at` の、一画素に `per` 個の標本の並びでの位置 (1/16 標本)。
///
/// # 契約
/// - 後: 一画素に一つなら `at` のまま。他は、画素の前の半分だけずらした位置の `per` 倍 @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[must_use]
pub const fn sample_place(at: i32, per: i32) -> i32 {
    if per == 1 { at } else { at.saturating_add(8).saturating_mul(per) }
}

/// 縁の滑らかさ `smoothing` の、一画素の横と縦の標本の数。
///
/// # 契約
/// - 後: 滑らかにしなければ 1 と 1、8x4 の番号なら 8 と 4、他は 8 と 8 @test(sake::guests gdipfill::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号は 3 から 5 だけ
#[must_use]
pub const fn density(smoothing: u32) -> (i32, i32) {
    match smoothing {
        ROUGH => (1, 1),
        SMOOTH_FOUR => (8, 4),
        _ => (8, 8),
    }
}

/// 1/16 画素の位置 `at` 以上の始めの標本。
///
/// # 契約
/// - 後: 画素の中心を画素の座標の整数に合わせ、画素の前の半分だけずらした位置から、切り上げた標本 @kani(gdiplus_covered_samples)
///
/// 篩型で絞らない: 位置はどの値でも
fn sample_from(at: i32, per: i32) -> i32 {
    ceil_div(sample_place(at, per), 16)
}

/// 塗る画素と、その標本。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// 横の標本。
    pub across: Samples,
    /// 縦の標本。
    pub down: Samples,
}

impl Area {
    /// 一画素の標本の数。
    #[must_use]
    pub const fn full(self) -> u32 {
        self.across.per.unsigned_abs().wrapping_mul(self.down.per.unsigned_abs())
    }
}

/// 長方形の塗りの届く所。
#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
    /// 受け取れない大きさ。
    TooLarge,
    /// 絵に触れない。
    Outside,
    /// 絵に触れる。塗る画素が無くても、絵を読み書きする。
    Touches(Option<Cover>),
}

/// 大きさが受け取る最大を超えるか。
///
/// # 契約
/// - 後: 絶対値が [`MOST`] 以下でなければ真。NaN も真 @test(sake::guests gdipdraw::the_default_host_matches_windows)
#[must_use]
pub const fn too_large(value: Real) -> bool {
    !value.abs().at_most(MOST)
}

/// 装置の画素で表した長方形 (x, y, 幅, 高さ) が、大きさ `size` の絵に触れるか。
///
/// # 契約
/// - 後: 左上が絵の右下より前にあり、右下が -1 より大きければ真 @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はゲストの値でどの値でも
#[must_use]
pub fn sighted([x, y, width, height]: [Real; 4], size: (u32, u32)) -> bool {
    let before = |at: Real, side: u32| at.below(Real::from_int(side.cast_signed()));
    before(x, size.0) && before(y, size.1) && HIDDEN.below(x + width) && HIDDEN.below(y + height)
}

/// 大きさ `size` の面の全ての画素を塗る所。
///
/// # 契約
/// - 後: 左上が (0, 0) で面の大きさの長方形を、縁を滑らかにせず塗る [`reach`] @test(sake::guests gdipmodeb::the_default_host_matches_windows) @test(the_whole_surface_is_touched)
#[must_use]
pub fn everywhere(size: Size<u32>) -> Reach {
    let side = |length: u32| Real::from_int(length.cast_signed());
    reach([Real::ZERO, Real::ZERO, side(size.width), side(size.height)], 3, (size.width, size.height))
}

/// 装置の画素で表した長方形 (x, y, 幅, 高さ) を、縁の滑らかさ `smoothing` で大きさ `size` の絵に塗ると届く所。
///
/// # 契約
/// - 前: 絵の幅と高さは 2^31 より小さい (絵を作る関数が負の大きさを拒む) @caller
/// - 後: 幅と高さが正なら、縁を滑らかにするときは幅か高さが、しないときは四つの値のどれかの絶対値が [`MOST`] を超えれば `TooLarge`。左上が絵の右下より前にあり、右下が -1 より大きければ `Touches`、他は `Outside`。幅か高さが 0 なら、縁を滑らかにしないときだけ、塗る画素の無い `Touches` になりうる。負か NaN なら `Outside` @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はゲストの値でどの値でも
#[must_use]
pub fn reach([x, y, width, height]: [Real; 4], smoothing: u32, size: (u32, u32)) -> Reach {
    let rough = smoothing == ROUGH;
    let filled = Real::ZERO.below(width) && Real::ZERO.below(height);
    let measured = if rough { [x, y, width, height] } else { [Real::ZERO, Real::ZERO, width, height] };
    if filled && measured.into_iter().any(|value| MOST.below(value.abs())) {
        return Reach::TooLarge;
    }
    let seen = sighted([x, y, width, height], size);
    let flat = rough && Real::ZERO.at_most(width) && Real::ZERO.at_most(height);
    if !seen || !filled && !flat {
        return Reach::Outside;
    }
    if !filled {
        return Reach::Touches(None);
    }
    let (wide, high) = density(smoothing);
    Reach::Touches(Some(Cover::Area(Area { across: Samples::between(x, x + width, wide), down: Samples::between(y, y + height, high) })))
}

/// 塗れる画素を決める、描く先の絵の側の条件。
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// 絵の幅と高さ。
    pub size: Size<u32>,
    /// 描く画素の [列, 行] の範囲。無い向きは絞らない。
    pub limits: [Option<(i64, i64)>; 2],
    /// 借りた面の塗ってよい矩形。絵なら無い。
    pub lent: Option<&'a [Block]>,
}

impl Frame<'_> {
    /// 描く先の切り抜き `drawn` で塗れる画素の、[列, 行] の範囲の並び。
    ///
    /// # 契約
    /// - 後: 切り抜きと、`limits` と、絵の中と、`lent` があればその矩形の全てに入る画素。空の範囲は無い @test(a_paintable_pixel_is_inside_every_limit)
    ///
    /// 篩型で絞らない: 位置はゲストの値でどの値でも
    #[must_use]
    pub fn paintable(self, drawn: &[Block]) -> Vec<[Range<u32>; 2]> {
        let [columns, lines] = self.limits.map(|limit| limit.map(|(from, to)| from..to));
        let span = |from: i32, to: i32| (i64::from(from), u64::from(to.max(from).abs_diff(from)));
        drawn
            .iter()
            .map(|block| {
                let ((left, across), (top, down)) = (span(block.left, block.right), span(block.top, block.bottom));
                [Stretch { from: left, count: across }.within(columns.clone(), self.size.width), Stretch { from: top, count: down }.within(lines.clone(), self.size.height)]
            })
            .flat_map(|area| self.cut(area))
            .filter(|area| area.iter().all(|range| !range.is_empty()))
            .collect()
    }

    /// 範囲 `area` を、借りた面の塗ってよい矩形で分けたもの。
    fn cut(self, area: [Range<u32>; 2]) -> Vec<[Range<u32>; 2]> {
        let Some(rects) = self.lent else { return vec![area] };
        let part = |range: &Range<u32>, from: i32, to: i32| {
            // 範囲の中に寄せた値は 32 ビットに入る。
            let edge = |at: i32| match u32::try_from(i64::from(at).clamp(i64::from(range.start), i64::from(range.end))) {
                Ok(at) => at,
                Err(std::num::TryFromIntError { .. }) => range.end,
            };
            edge(from)..edge(to)
        };
        let [columns, lines] = &area;
        rects.iter().map(|rect| [part(columns, rect.left, rect.right), part(lines, rect.top, rect.bottom)]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Reach, everywhere};
    use crate::clip::Block;
    use proptest::prelude::*;
    use sake_geom::Size;

    fn block() -> impl Strategy<Value = Block> {
        (-8i32..32, -8i32..32, -8i32..32, -8i32..32).prop_map(|(left, top, right, bottom)| Block { left, top, right, bottom })
    }

    proptest! {
        #[test]
        fn the_whole_surface_is_touched(width in 1u32..4096, height in 1u32..4096) {
            let touched = matches!(everywhere(Size { width, height }), Reach::Touches(Some(_)));
            prop_assert!(touched);
        }

        #[test]
        fn a_paintable_pixel_is_inside_every_limit(
            size in (1u32..24, 1u32..24),
            drawn in prop::collection::vec(block(), 0..3),
            lent in prop::option::of(prop::collection::vec(block(), 0..3)),
            limits in [prop::option::of((-8i64..32, -8i64..32)), prop::option::of((-8i64..32, -8i64..32))],
            x in 0i32..32,
            y in 0i32..32,
        ) {
            let frame = Frame { size: Size { width: size.0, height: size.1 }, limits, lent: lent.as_deref() };
            let areas = frame.paintable(&drawn);
            let within = |block: &Block| block.left <= x && x < block.right && block.top <= y && y < block.bottom;
            let limited = |at: i32, limit: Option<(i64, i64)>| limit.is_none_or(|(from, to)| from <= i64::from(at) && i64::from(at) < to);
            let wanted = u32::try_from(x).unwrap() < size.0
                && u32::try_from(y).unwrap() < size.1
                && limited(x, limits[0])
                && limited(y, limits[1])
                && drawn.iter().any(within)
                && lent.as_ref().is_none_or(|rects| rects.iter().any(within));
            let found = areas.iter().any(|[columns, lines]| columns.contains(&u32::try_from(x).unwrap()) && lines.contains(&u32::try_from(y).unwrap()));
            prop_assert_eq!(found, wanted);
        }
    }
}
