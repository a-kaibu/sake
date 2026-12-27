//! 字を画素に置くときの、大きさ・余白・寄せの量の計算。

use crate::text::measure::{GRID, whole};
use crate::text::spread::{Cell, Scale, inner};
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

/// 左右の余白の、em に対する割合 (1/6)。
const MARGIN: Real = Real::from_bits(0x3e2a_aaab);

/// 長さ 1 を `per` に分けた単位。
#[derive(Clone, Copy, Debug)]
pub struct Steps {
    /// 長さ 1 の中の単位の数。
    pub per: Real,
}

impl Steps {
    /// 長さ `value` の単位の数 (一番近い数)。
    #[must_use]
    pub fn of(self, value: Real) -> i64 {
        i64::from(whole(value * self.per))
    }
}

/// 画素を `parts` に分けた位置の単位。
#[derive(Clone, Copy, Debug)]
pub struct Parts(pub i64);

/// 単位の位置を画素と画素の中の位置に分けたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    /// 画素。
    pub pixel: i64,
    /// 画素の中の位置 (0 から)。
    pub part: i64,
}

impl Parts {
    /// 位置 `place` を画素と画素の中の位置に分ける。分け方が 0 なら 0。
    #[must_use]
    pub fn split(self, place: i64) -> Split {
        let pixel = sake_raster::division::floor_div(place, self.0);
        Split { pixel, part: place.checked_rem_euclid(self.0).absent(Absent::Empty, 0) }
    }

    /// 位置 `place` の画素の長さ。32 ビットを超えれば `None`。
    #[must_use]
    pub fn length(self, place: i64) -> Option<Real> {
        match (i32::try_from(place), i32::try_from(self.0)) {
            (Ok(place), Ok(parts)) => Some(Real::from_int(place) / Real::from_int(parts)),
            _ => None,
        }
    }
}

/// 文章の大きさと、描く先の倍率。
#[derive(Clone, Copy, Debug)]
pub struct Scaled {
    /// em の世界の長さ。
    pub size: Real,
    /// 世界の長さ 1 の画素の数。
    pub dots: Real,
}

impl Scaled {
    /// em の画素の数。
    #[must_use]
    pub fn em(self) -> Real {
        self.size * self.dots
    }

    /// 形を作る大きさ。倍率を大きさの逆数で求めて大きさに掛け直すので、ちょうど .5 の幾つかで em の画素の数より一つ小さい。
    #[must_use]
    pub fn hinted(self) -> Real {
        self.size * (self.em() * (Real::ONE / self.size))
    }
}

/// 寄せて置くときの、em の画素の数と、書体の em の単位の数。
#[derive(Clone, Copy, Debug)]
pub struct Paced {
    /// em の画素の数。
    pub em: Real,
    /// 余白を付けないか。
    pub typographic: bool,
}

/// 寄せてずらす前の始まりと、ずらす画素の長さ。
#[derive(Clone, Copy, Debug)]
pub struct Slid {
    /// ずらす前の画素の位置。
    pub start: Real,
    /// ずらす画素の長さ。
    pub by: Real,
}

impl Slid {
    /// ずらした後の画素の位置。
    #[must_use]
    pub fn place(self) -> Real {
        self.start + self.by
    }
}

impl Paced {
    /// 画素の数 `room` に、片側の余白の画素の数を足した数。
    #[must_use]
    pub fn padded(self, room: i64) -> i64 {
        room.saturating_add(self.margin_pixels())
    }

    /// 片側の余白の画素の長さ。
    #[must_use]
    pub fn margin(self) -> Real {
        if self.typographic { Real::ZERO } else { self.em * MARGIN }
    }

    /// 画素 1 の、書体の em の単位 `units` に対する 16.16 の倍率。
    #[must_use]
    pub fn scale(self, units: u16) -> i64 {
        i64::from(whole(self.em / Real::from_int(i32::from(units)) * Real::from_int(0x1_0000)))
    }

    /// 端の字の墨が送り幅の内に残す画素の 1/16 の数 `reach` (はみ出せば負) が、余白を超えてはみ出すか。32 ビットを超えれば `None`。
    #[must_use]
    pub fn beyond(self, reach: i64) -> Option<bool> {
        let widest = self.margin() * Real::from_int(16);
        i32::try_from(reach).ok().map(|reach| widest.below(Real::from_int(reach).minus()))
    }

    /// 端の字の墨が `reach` 残すとき、その側で詰めずに吸える画素の数。
    #[must_use]
    pub fn room(self, reach: i64) -> i64 {
        i64::from(self.margin().floored()).saturating_add(reach / 16)
    }

    /// 余白の画素の数。余白を付けないなら 0。
    #[must_use]
    pub fn margin_pixels(self) -> i64 {
        i64::from(self.margin().floored())
    }

    /// 行に割り付ける細かさの長さ `units` (em の 1/2048) の画素の長さ。32 ビットを超えれば `None`。
    #[must_use]
    pub fn length(self, units: i64) -> Option<Real> {
        i32::try_from(units).ok().map(|units| Real::from_int(units) * self.em / GRID)
    }
}

/// 寄せる側の余白の残りから、行を詰めずに吸える画素の数。
#[derive(Clone, Copy, Debug)]
pub struct Sides {
    /// 左に吸える数。
    pub left: i64,
    /// 右に吸える数。
    pub right: i64,
}

impl Sides {
    /// 寄せる位置 `align` の行が吸える数。中央は小さい方の 2 倍。
    #[must_use]
    pub fn limit(self, align: u32) -> i64 {
        match align {
            0 => self.right,
            2 => self.left,
            _ => self.left.min(self.right).saturating_mul(2),
        }
    }
}

/// 吸った画素の数 `absorbed` を、寄せる位置 `align` で始まりにずらす長さ。
#[must_use]
pub fn slid(absorbed: i32, align: u32) -> Real {
    let absorbed = Real::from_int(absorbed);
    match align {
        0 => Real::ZERO,
        2 => absorbed,
        _ => absorbed / Real::from_int(2),
    }
}

/// 字 `cells` の並びの、始めと終わりの空白を除いた送り幅の和 (em の単位)。
#[must_use]
pub fn nominal(cells: &[Cell]) -> i64 {
    let inside = inner(cells);
    cells.iter().take(inside.end).skip(inside.start).fold(0_i64, |sum, cell| sum.saturating_add(cell.nominal))
}

/// 割り付けた幅の字を順に置いた位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walked {
    /// 字ごとの、画素を分けた単位の位置。
    pub places: Vec<i64>,
    /// 線を引く字の幅の和 (em の 1/2048)。
    pub ruled: i64,
}

/// 幅の並びを置く始まり。
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// 始まりの画素。
    pub pixel: i64,
    /// 画素を分ける数。
    pub parts: i32,
    /// 線を引く字の数。
    pub ruled: usize,
}

impl Walk {
    /// 幅 `widths` の字を順に置く。位置が 32 ビットを超えれば `None`。
    #[must_use]
    pub fn walk(self, scale: Scale, widths: &[i64]) -> Option<Walked> {
        let start = self.pixel.saturating_mul(i64::from(self.parts));
        let (mut along, mut ruled) = (0_i64, 0_i64);
        let mut places = Vec::with_capacity(widths.len());
        for (index, width) in widths.iter().enumerate() {
            places.push(start.saturating_add(scale.parts(along, self.parts)?));
            along = along.saturating_add(*width);
            if index < self.ruled {
                ruled = along;
            }
        }
        Some(Walked { places, ruled })
    }
}

#[cfg(test)]
mod tests;
