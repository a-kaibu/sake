//! 文章の大きさの数の決まり方。guest/gdipsize.golden と guest/gdipmeas.golden の全ての答えと一ビットまで一致する。

use sake_num::{Absent, OrAbsent as _};
use crate::font::cells::Cells;
use crate::text::layout::{Fit, Tabs};
use sake_vector::real::Real;

mod placing;


/// 活字の並べ方の他で、字の間を広げる倍率 (1.03)。
pub(super) const TRACKING: Real = Real::from_bits(0x3f83_d70a);
/// 太字を作るときに広げる幅の、em に対する割合 (0.02)。
const EMBOLDENED: Real = Real::from_bits(0x3ca3_d70a);
/// 行に割り付ける測り方の、em の細かさ (2048)。
pub const GRID: Real = Real::from_bits(0x4500_0000);
/// em が細かさと同じ書体。
const GRID_EM: u16 = 2048;
/// 字を足すだけの測り方の、左右の余白の em に対する割合 (1/6)。
const MARGIN: Real = Real::from_bits(0x3e2a_aaab);
/// 行に割り付ける測り方の、左右の余白の和。
const LAID_MARGINS: i32 = 682;
/// 高さに足す余白の、em に対する割合の逆数 (8)。
const PADDING: Real = Real::from_bits(0x4100_0000);
/// 行の高さの四分の一。
const QUARTERS: i64 = 4;

/// 測り方を決めるフォントの値。
#[derive(Clone, Copy, Debug)]
pub struct Ruler {
    /// 描く先の長さの単位の、em の大きさ。
    pub size: Real,
    /// 書体の寸法。
    pub cells: Cells,
    /// 活字の並べ方 (字の間を広げず、余白を置かない) か。
    pub typographic: bool,
}

/// 書体の細かさの送り幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Advance {
    /// hmtx の幅。
    pub units: u16,
    /// 太字を作るために広げるか。
    pub bold: bool,
}

/// 文章を置く所。
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// 左・上・幅・高さ。
    pub rect: [Real; 4],
    /// 行の向きの位置 (0 から 2)。
    pub align: u32,
    /// 行の並ぶ向きの位置 (0 から 2)。
    pub line_align: u32,
    /// 答えを幅と高さで切るか。
    pub clips: bool,
}

/// 幅の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// 限らない。
    Free,
    /// 左右の余白を除いた幅。
    Of(i64),
    /// 負の幅で、一字も入らない。
    Nothing,
}

/// 行の数の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    /// 限らない (削らない並べ方)。
    Any,
    /// 全て入る行だけ (LineLimit)。
    Whole,
    /// 四分の一が入る行も。
    Quarter,
}

/// 測った答え: 左・上・幅・高さと、入った字の数と行の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// 左・上・幅・高さ。
    pub bounds: [Real; 4],
    /// 長方形で切らない左と上。
    pub corner: [Real; 2],
    /// 入った字の数。
    pub letters: usize,
    /// 行の数。
    pub lines: usize,
}

impl Size {
    /// 文章の無い答え。
    pub const NONE: Size = Size { bounds: [Real::ZERO; 4], corner: [Real::ZERO; 2], letters: 0, lines: 0 };
}

/// 一番近い整数 (同じ近さなら大きい方)。
///
/// # 契約
/// - 後: NaN と 32 ビットに入らない数は -2^31 @test(sake::guests gdipsize::the_default_host_matches_windows)
#[must_use]
pub fn whole(value: Real) -> i32 {
    value.to_int().cast_signed()
}

/// 送り幅の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widths {
    /// 書体の細かさ (字を足すだけの一行)。
    Designed,
    /// 行に割り付ける細かさ。
    Laid,
}

/// 一つの字の送り幅。
#[derive(Clone, Copy, Debug)]
pub struct Advanced {
    /// 送り幅。
    pub width: i64,
    /// 単位。
    pub widths: Widths,
    /// 描く先の長さ 1 の画素の数。
    pub dots: Real,
}

impl Ruler {
    /// 字の間を広げる倍率。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 1、他は 1.03 @test(sake::guests gdipsize::the_default_host_matches_windows)
    const fn tracking(&self) -> Real {
        if self.typographic { Real::ONE } else { TRACKING }
    }

    /// 書体の em の細かさ。
    ///
    /// # 契約
    /// - 後: 0 でない em @test(sake::guests gdipsize::the_default_host_matches_windows)
    fn em(&self) -> Real {
        Real::from_int(i32::from(self.cells.em))
    }

    /// 字を足すだけの測り方のできる大きさか。`dots` は描く先の長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 後: em の画素の数が、書体の em の細かさ以下なら真。NaN は偽 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn sums(&self, dots: Real) -> bool {
        (self.size * dots).at_most(self.em())
    }

    /// 行に割り付ける測り方の数が 32 ビットに入る大きさか。
    ///
    /// # 契約
    /// - 後: 行の高さが正なら真 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn is_measurable(&self) -> bool {
        self.size.is_finite() && self.fineness().is_finite() && self.line() > 0
    }

    /// 書体の細かさの長さ `units` の、描く先の長さ。
    ///
    /// # 契約
    /// - 後: em の大きさを掛けてから em で割った数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn world(&self, units: i32) -> Real {
        Real::from_int(units) * self.size / self.em()
    }

    /// 描く先の長さ 1 の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 2048 を em の大きさで割った数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn fineness(&self) -> Real {
        GRID / self.size
    }

    /// 始めの幅 `first` と間隔 `widths` のタブの位置。位置が 32 ビットに入らなければ `None`。
    ///
    /// # 契約
    /// - 後: 始めの幅と間隔を順に足した位置を、行に割り付ける細かさに丸めた位置。最後の間隔は丸めて持つ @test(tab_stops_do_not_go_back) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn stops(&self, first: Real, widths: &[Real]) -> Option<Tabs> {
        let grid = |stop: Real| Some(self.gridded(stop)).filter(|units| *units >= 0).map(i64::from);
        let mut at = first;
        let mut stops = Vec::new();
        for width in widths {
            at = at + *width;
            stops.push(grid(at)?);
        }
        Some(Tabs { stops, last: grid(widths.last().copied().absent(Absent::Empty, Real::ZERO))? })
    }

    /// 画素の位置 `from` の字の、後ろの画素の位置。
    ///
    /// # 契約
    /// - 後: `from` に送り幅を画素に直して足した数 @test(an_advance_moves_forward) @test(sake::guests gdiphk::the_default_host_matches_windows)
    #[must_use]
    pub fn ahead(&self, from: Real, advance: Advanced) -> Real {
        let units = match i32::try_from(advance.width) {
            Ok(units) => units,
            Err(std::num::TryFromIntError { .. }) => i32::MAX,
        };
        let long = match advance.widths {
            Widths::Designed => self.world(units),
            Widths::Laid => Real::from_int(units) / self.fineness(),
        };
        from + long * advance.dots
    }

    /// 書体の細かさの長さ `units` の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 掛ける順まで Windows と同じ数 @test(sake::guests gdipsize::the_default_host_matches_windows)
    fn fine(&self, units: i32) -> Real {
        Real::from_int(units) * (self.size / self.em() * self.fineness())
    }

    /// 送り幅 `width` を、太字なら em の 0.02 だけ広げた幅。
    ///
    /// # 契約
    /// - 後: 太字でなければそのままの幅 @test(sake::guests gdipsize::the_default_host_matches_windows)
    fn emboldened(&self, width: Advance) -> i32 {
        i32::from(width.units).saturating_add(if width.bold { whole(self.em() * EMBOLDENED) } else { 0 })
    }

    /// 送り幅 `width` の字の、字を足すだけの測り方の幅 (書体の細かさ)。
    ///
    /// # 契約
    /// - 後: 太字の幅を足してから、字の間を広げて丸めた幅 @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn summed(&self, width: Advance) -> i32 {
        whole(Real::from_int(self.emboldened(width)) * self.tracking())
    }

    /// 送り幅 `width` の字の、行に割り付ける測り方の幅。`tracked` なら字の間を広げる。
    ///
    /// # 契約
    /// - 後: em が 2048 の書体の太字は丸める前に、他の書体の太字は丸めた後に広げた幅 @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdiplay::the_default_host_matches_windows)
    #[must_use]
    pub fn laid(&self, width: Advance, tracked: bool) -> i64 {
        let tracking = if tracked { self.tracking() } else { Real::ONE };
        if self.cells.em == GRID_EM {
            return i64::from(whole(self.fine(self.emboldened(width)) * tracking));
        }
        let widened = if width.bold { i64::from(self.cells.em.saturating_sub(1).wrapping_div(50)) } else { 0 };
        i64::from(whole(self.fine(i32::from(width.units)) * tracking)).saturating_add(widened)
    }

    /// 描く先の長さ `value` の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 丸めた長さ。NaN と 32 ビットに入らない数は -2^31 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn gridded(&self, value: Real) -> i32 {
        whole(value * self.fineness())
    }

    /// 高さに足す余白。
    ///
    /// # 契約
    /// - 後: 活字の並べ方なら 0、他は em の大きさの 1/8 @test(sake::guests gdipsize::the_default_host_matches_windows)
    fn padding(&self) -> Real {
        if self.typographic { Real::ZERO } else { self.size / PADDING }
    }

    /// 行に割り付ける測り方の、行の幅の上限。
    ///
    /// # 契約
    /// - 後: 幅が 0 に丸まるか、負でない測れない数なら限らない。負なら一字も入らない。他は左右の余白を除いた、0 以上の幅 @kani(gdiplus_text_rooms) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn room(&self, width: Real) -> Room {
        match self.gridded(width) {
            0 => Room::Free,
            _ if width.below(Real::ZERO) => Room::Nothing,
            i32::MIN => Room::Free,
            units => Room::Of(i64::from(units).saturating_sub(i64::from(self.margins())).max(0)),
        }
    }

}

#[cfg(test)]
mod tests;
