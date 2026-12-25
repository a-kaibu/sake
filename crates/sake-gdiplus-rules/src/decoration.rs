//! 文章の下線と打ち消し線の位置と太さ。

#[cfg(test)]
mod tests;

use sake_vector::real::Real;

/// 線の高さを合わせる、em を分ける数 (2048)。
const GRID: Real = Real::from_bits(0x4500_0000);
/// 命令の決めた送り幅で並べる字の、始めの空白の後ろの位置の、1 画素を分ける数。
const GRAINS: Real = Real::from_bits(0x4180_0000);

/// 書体の一本の線の寸法。どちらも書体の細かさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metric {
    /// 基線から線の位置までの、上向きの長さ。
    pub above: i16,
    /// 線の太さ。
    pub thickness: i16,
}

/// 引く線の寸法。どちらも書体の細かさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// 基線から下への長さ。
    pub down: i32,
    /// 線の太さ。
    pub width: i32,
}

/// 書体の線の寸法 `metric` の線。`wanted` が偽なら引かない。
#[must_use]
pub fn mark(wanted: bool, metric: Metric) -> Option<Mark> {
    wanted.then(|| Mark { down: i32::from(metric.above).wrapping_neg(), width: i32::from(metric.thickness) })
}

/// 値 `value` の一番近い整数。
fn nearest(value: Real) -> i32 {
    value.to_int().cast_signed()
}

/// 画素の長さ `width` の線の太さ。一番近い整数で、1 より細くしない。
#[must_use]
pub fn thickness(width: Real) -> Real {
    Real::from_int(nearest(width).max(1))
}

/// 字を画素に合わせた行の、線の高さを測る基線。`base` は合わせる前の基線の y、`em` は em の画素の数。
///
/// 一番近い画素の境までの長さを、em の 1/2048 の一番近い数に直して足す。
#[must_use]
pub fn snapped(base: Real, em: Real) -> Real {
    let away = Real::from_int(nearest(base)) - base;
    base + Real::from_int(nearest(away * GRID / em)) * em / GRID
}

/// 位置 `value` の、1 画素を `parts` に分けた数。1/16 画素に切り捨ててから、一番近い数に丸める。
#[must_use]
pub fn settled_at(value: Real, parts: i32) -> i32 {
    let grains = Real::from_int((value * GRAINS).floored());
    nearest(grains * Real::from_int(parts) / GRAINS)
}

/// 行の字のうち、線を引く字の数。`blanks` は字ごとに空白かで、行の終わりの空白には引かない。
#[must_use]
pub fn ruled(blanks: impl Iterator<Item = bool>) -> usize {
    let mut stop = 0;
    for (at, blank) in blanks.enumerate() {
        if !blank {
            stop = at.saturating_add(1);
        }
    }
    stop
}

/// 行に割り付けた一つの並びの、線の両端をどう決めるか。
#[derive(Clone, Copy, Debug)]
pub struct LaidRun {
    /// 行の終わりの並びか。
    pub last: bool,
    /// 始めと終わりの空白を除いた字の数。
    pub letters: usize,
    /// 並びの始まりの x (画素)。
    pub from: Real,
    /// 測った幅での終わりの x (画素)。
    pub measured: Real,
    /// 線を引く字の、詰めた送り幅の和 (画素)。無ければ `None`。
    pub fitted: Option<Real>,
}

impl LaidRun {
    /// 線の両端の x。引かなければ `None`。
    ///
    /// 終わりの並びの線は詰めた送り幅の和で終わる。空白でない字が一つだけの並びは送り幅を合わせないので、途中の並びと同じく測った幅で終わる。
    #[must_use]
    pub fn ends(self) -> Option<[Real; 2]> {
        if !self.last || self.letters == 1 {
            Some([self.from, self.measured])
        } else {
            self.fitted.map(|long| [self.from, self.from + long])
        }
    }
}
