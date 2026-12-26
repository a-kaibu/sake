//! 行と字を描く先に置く位置。長さは世界の単位で、描く先の画素へは倍率 `dots` (長さ 1 の画素の数) を掛ける。

use crate::decoration::thickness;
use crate::text::measure::whole;
use core::ops::Range;
use sake_vector::real::Real;

/// 字を足すだけの一行の横の位置。
#[derive(Clone, Copy, Debug)]
pub struct Across {
    /// 行の左の端 (世界)。
    pub left: Real,
    /// 倍率。
    pub dots: Real,
}

impl Across {
    /// 左の端を `margin` だけ右へずらしたもの。
    #[must_use]
    pub fn moved(self, margin: Real) -> Across {
        Across { left: self.left + margin, ..self }
    }

    /// 左の端から `along` だけ右の画素の位置。
    #[must_use]
    pub fn at(self, along: Real) -> Real {
        (self.left + along) * self.dots
    }
}

/// 字を足すだけの一行の基線。
#[derive(Clone, Copy, Debug)]
pub struct Snapped {
    /// 行の上の辺 (世界)。
    pub top: Real,
    /// 倍率。
    pub dots: Real,
}

impl Snapped {
    /// 上の高さ `above` (世界) の基線の画素の位置。上の高さは画素の数に丸め、世界の長さに戻して上の辺に足してから倍率を
    /// 掛ける。ちょうど .5 の位置は、この順の丸めで下がることがある。
    #[must_use]
    pub fn base(self, above: Real) -> Real {
        let above = whole(above * self.dots);
        (self.top + Real::from_int(above) / self.dots) * self.dots
    }
}

/// 割り付けた行の中の横の位置。位置は世界の単位の `fineness` 分の 1 を単位に数える。
#[derive(Clone, Copy, Debug)]
pub struct Column {
    /// 枠の左の端 (世界)。
    pub left: Real,
    /// 世界の長さ 1 の中の位置の単位の数。
    pub fineness: Real,
    /// 倍率。
    pub dots: Real,
    /// 行の始まりの、枠の左の端からの位置。
    pub from: i64,
}

impl Column {
    /// 寄せで `shift` ずらした行の始まり。余白の和 `margins` の半分が左に付く。
    #[must_use]
    pub fn indented(self, Indent { shift, margins }: Indent) -> Column {
        let from = i64::from(shift).saturating_add(i64::from(margins.wrapping_div(2)));
        Column { from, ..self }
    }

    /// 行の始まりから `x` の画素の位置。32 ビットを超えれば `None`。
    #[must_use]
    pub fn across(&self, x: i64) -> Option<Real> {
        let place = i32::try_from(self.from.saturating_add(x));
        match place {
            Ok(place) => Some((self.left + Real::from_int(place) / self.fineness) * self.dots),
            Err(core::num::TryFromIntError { .. }) => None,
        }
    }
}

/// 行の始まりを決める長さ。
#[derive(Clone, Copy, Debug)]
pub struct Indent {
    /// 寄せでずれる位置。
    pub shift: i32,
    /// 左右の余白の和。
    pub margins: i32,
}

/// 割り付けた行の縦の位置。`down` は枠の上の辺から行の上までの位置。
#[derive(Clone, Copy, Debug)]
pub struct Stack {
    /// 枠の上の辺 (世界)。
    pub top: Real,
    /// 世界の長さ 1 の中の位置の単位の数。
    pub fineness: Real,
    /// 倍率。
    pub dots: Real,
    /// 行の上から基線まで (世界)。
    pub above: Real,
    /// 行の高さ (位置の単位)。
    pub line: i32,
}

impl Stack {
    /// 行の基線の画素の位置。上の高さは丸めない。
    #[must_use]
    pub fn base(&self, down: i32) -> Real {
        (self.top + Real::from_int(down) / self.fineness + self.above) * self.dots
    }

    /// 行の上の辺と下の辺の画素の位置。
    #[must_use]
    pub fn edges(&self, down: i32) -> (Real, Real) {
        let upper = self.top + Real::from_int(down) / self.fineness;
        (upper * self.dots, (upper + Real::from_int(self.line) / self.fineness) * self.dots)
    }

    /// 次の行の上の位置。32 ビットを超えれば `None`。
    #[must_use]
    pub const fn next(&self, down: i32) -> Option<i32> {
        down.checked_add(self.line)
    }
}

/// 基線の下 (上) に引く線の置き場所。
#[derive(Clone, Copy, Debug)]
pub struct Under {
    /// 基線の画素の位置。
    pub base: Real,
    /// 倍率。
    pub dots: Real,
}

impl Under {
    /// 基線から `down` (世界) 下の線の、画素の位置。
    #[must_use]
    pub fn level(self, down: Real) -> Real {
        self.base + down * self.dots
    }

    /// 世界の太さ `width` の線の画素の太さ。
    #[must_use]
    pub fn width(self, width: Real) -> Real {
        thickness(width * self.dots)
    }
}

/// 字を足すだけの一行の、左の端からの位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Along(pub i32);

impl Along {
    /// 幅 `width` の字の後ろの位置。
    #[must_use]
    pub const fn past(self, width: i32) -> Along {
        Along(self.0.wrapping_add(width))
    }
}

/// 行の字の並びの終わりの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stops {
    /// 線を引く字の終わり。
    pub ruled: usize,
    /// 改行の字を除いた終わり。
    pub printed: usize,
}

/// 字の並び `shown` の終わりの、線を引く字の数 `ruled` と、後ろの改行の字の数 `breaks`。
#[derive(Clone, Copy, Debug)]
pub struct Tail {
    /// 始めから線を引く字の数。
    pub ruled: usize,
    /// 後ろの改行の字の数。
    pub breaks: usize,
}

impl Tail {
    /// 字の並び `shown` の中の終わりの番号。
    #[must_use]
    pub const fn stops(self, shown: &Range<usize>) -> Stops {
        Stops { ruled: shown.start.saturating_add(self.ruled), printed: shown.end.saturating_sub(self.breaks) }
    }
}

#[cfg(test)]
mod tests;
