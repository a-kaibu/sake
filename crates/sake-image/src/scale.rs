//! 絵の大きさの変換 (WIC の IWICBitmapScaler の五つの補間)。
//!
//! 出力の画素は、一つずつ源の画素だけから決まる。だから出力の一部は、源の読む行 ([`Part::reads`]) だけを受け取って作れる。
//! 計算は横、縦の順で、最近傍はそのまま、線形と三次は整数、面積の平均 (Fant) と高品質の三次は単精度で足す。
//! 規則は Windows の答え (kikizake の wicscale の記録) で決めた。

mod order;
#[cfg(kani)]
mod proofs;
mod taps;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use std::rc::Rc;

pub use self::order::Held;
use self::order::{Order, Origin, Placed, columns, order};
use self::taps::{Side, Tap, cubic, fant, high_quality, linear, nearest};
use crate::convert::{Conversion, Refused};
use crate::linear::whole;
use crate::palette::Palette;
use crate::place::{Rect, Size, index};
use crate::Format;

mod part;
mod sums;
mod layout;

pub use part::{Part};
use sums::{Row, byte, divided, held, high_half, line, rounded, sample, summed};
use layout::{Layout, formats};

/// 補間の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Interpolation {
    /// 出力の画素の右下の端の下にある画素。
    #[save(1)]
    Nearest,
    /// 二つずつの画素の線形の補間。
    #[save(2)]
    Linear,
    /// 四つずつの画素の三次の補間。
    #[save(3)]
    Cubic,
    /// 出力の画素に写る全ての画素の平均。
    #[save(4)]
    Fant,
    /// 縮小の比に合わせて広がる三次の補間。
    #[save(5)]
    HighQualityCubic,
}

/// 大きさの変換を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleRefused {
    /// 計算する形式へ変えられない。
    Conversion(Refused),
    /// 答えが単精度の小数の形式になる (16 ビットの灰色と、透明度つきの 64 ビットの Fant)。
    FloatAnswer,
    /// 一辺が 0 か、2^24 を超える (単精度の計算が画素の番目を区別できない)。
    Extent,
}

/// 一辺の上限。
const EXTENT: u32 = 1 << 24;

/// 大きさの変換。
#[derive(Clone, Debug, Save)]
pub struct Scaler {
    #[save(1)]
    mode: Interpolation,
    #[save(2)]
    source: Size,
    #[save(3)]
    target: Size,
    #[save(4)]
    into: Conversion,
    #[save(5)]
    out: Conversion,
    #[save(6)]
    layout: Layout,
}

/// 出力の一部の作り方。
#[derive(Clone, Debug)]
enum Plan {
    /// 画素をそのまま取る。
    Taken(Vec<u32>),
    /// 整数の重さ。真なら三次。
    Fixed(Vec<[Tap<i32>; 4]>, Vec<[Tap<i32>; 4]>, bool),
    /// 単精度の重さ。真なら横の和を四つの列に分ける (色が一つの高品質の三次)。
    Float(Vec<Vec<Tap<f32>>>, Vec<Vec<Tap<f32>>>, bool),
}

/// 計算に使う源の行。
struct Lines<'a> {
    /// 値の並び。前の写しから残る行の後に、読んだ行。
    rows: &'a [Vec<u16>],
    /// 残る行の数。
    held: usize,
    /// 初めの列の番目。
    left: u32,
}

impl Lines<'_> {
    /// `placed` の場所 `at` の行の、[`Lines::rows`] の番目。
    ///
    /// # 契約
    /// - 後: その行の番目。場所が無ければ並びの外 @test(kept_rows_show_the_old_pixels)
    fn at(&self, placed: &Placed, at: usize) -> usize {
        match placed.from.get(at) {
            Some(&Origin::Held(at)) => at,
            Some(&Origin::Read(at)) => self.held.saturating_add(at),
            None => usize::MAX,
        }
    }
}

impl Scaler {
    /// 形式 `from` (パレット `palette`) の大きさ `source` の絵を、大きさ `target` にする変換。
    ///
    /// # 契約
    /// - 拒む: 一辺が 0 か 2^24 を超えるか、答えが単精度の小数になるか、計算する形式へ変えられなければ断る @test(refusals_name_their_reason)
    /// - 後: 大きさの変換 @test(pictures_match_the_measured_rules)
    pub fn new(mode: Interpolation, from: Format, palette: Option<&Palette>, source: Size, target: Size) -> Result<Scaler, ScaleRefused> {
        for side in [source.width, source.height, target.width, target.height] {
            if side == 0 || side > EXTENT {
                return Err(ScaleRefused::Extent);
            }
        }
        let (work, answer) = formats(mode, from)?;
        let into = Conversion::new(from, palette, work, None).map_err(ScaleRefused::Conversion)?;
        let out = Conversion::new(work, None, answer, None).map_err(ScaleRefused::Conversion)?;
        Ok(Scaler { mode, source, target, into, out, layout: Layout::of(work) })
    }

    /// 形式 `from` を `mode` で変換するときの、答える形式。
    ///
    /// # 契約
    /// - 拒む: 答えが単精度の小数になれば断る @test(refusals_name_their_reason)
    /// - 後: [`Scaler::new`] の作る物の [`Scaler::format`] @test(formats_match_the_measured_ones)
    pub fn answering(mode: Interpolation, from: Format) -> Result<Format, ScaleRefused> {
        Ok(formats(mode, from)?.1)
    }

    /// 答える形式。
    ///
    /// # 契約
    /// - 後: 作る画素の形式 @test(formats_match_the_measured_ones)
    #[must_use]
    pub const fn format(&self) -> Format {
        self.out.to()
    }

    /// 源の大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの源の大きさ @test(pictures_match_the_measured_rules)
    #[must_use]
    pub const fn source_size(&self) -> Size {
        self.source
    }

    /// 源の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの源の形式 @test(formats_match_the_measured_ones)
    #[must_use]
    pub const fn source_format(&self) -> Format {
        self.into.from()
    }

    /// 出力の大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの先の大きさ @test(pictures_match_the_measured_rules)
    #[must_use]
    pub const fn size(&self) -> Size {
        self.target
    }

    /// 幅 `width` の、源と同じ大きさの出力の行 `source` を、答える形式にする。
    ///
    /// # 契約
    /// - 後: 計算する形式を通した、答える形式の行 @test(rows_of_the_same_size_only_change_their_format)
    #[must_use]
    pub fn converted(&self, width: u32, source: &[u8]) -> Vec<u8> {
        let (read, work, answer) = (Row::new(self.into.from(), width), Row::new(self.into.to(), width), Row::new(self.out.to(), width));
        let mut out = Vec::new();
        for line in source.chunks(read.bytes) {
            let (mut middle, mut row) = (vec![0; work.bytes], vec![0; answer.bytes]);
            self.into.row(width, line, &mut middle);
            self.out.row(width, &middle, &mut row);
            out.extend_from_slice(&row);
        }
        out
    }

    /// 出力の矩形 `shown` の、前の写しから `held` が残るときの作り方。
    ///
    /// # 契約
    /// - 拒む: `shown` が空か、出力からはみ出せば `None` @test(parts_are_parts_of_the_whole)
    /// - 後: 読む源の行の順と、作り方 @test(parts_are_parts_of_the_whole) @test(rows_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn part(&self, shown: Rect, held: &Held) -> Option<Part<'_>> {
        if shown.size.width == 0 || shown.size.height == 0 || !self.target.holds(shown) {
            return None;
        }
        let across = Side { from: self.source.width, to: self.target.width, start: shown.x, count: shown.size.width };
        let down = Side { from: self.source.height, to: self.target.height, start: shown.y, count: shown.size.height };
        let plan = match self.mode {
            Interpolation::Nearest => Plan::Taken(nearest(across)),
            Interpolation::Linear => Plan::Fixed(linear(across), linear(down), false),
            Interpolation::Cubic => Plan::Fixed(cubic(across), cubic(down), true),
            Interpolation::Fant => Plan::Float(fant(across), fant(down), false),
            Interpolation::HighQualityCubic => Plan::Float(high_quality(across), high_quality(down), self.layout.channels == 1),
        };
        let order = order(self.mode, (shown.x, shown.size.width), down, held);
        Some(Part { scaler: self, shown, columns: columns(self.mode, across), order, plan })
    }
}
