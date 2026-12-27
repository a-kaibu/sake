//! 回したり傾けたり裏返したりして置く絵の、描く画素と、画素が拾う元の画素 (guest/gdiprt.golden)。

mod tap;
#[cfg(test)]
mod tests;

pub use tap::{Cross, Source, Tap};

use sake_geom::{Point as Spot2, Size};
use sake_vector::real::Real;

use crate::grid::first_pixel;
use crate::Point;
use crate::matrix::{Matrix, Order};
use crate::paint::area::{ROUGH, Reach, sighted};
use crate::paint::cover::{Cover, Line};
use crate::paint::sample::{Blend, Boxed};
use crate::paint::shape::Shape;

/// 1/16 画素。
const FINE: Real = Real::from_bits(0x4180_0000);
/// 扱う座標の大きさの上限 (2^20)。
const MOST: Real = Real::from_bits(0x4980_0000);
/// 固定小数点 16.16 の 1。
const ONE: i64 = 0x1_0000;

/// 単精度の数を、下 64 ビットが小数の固定小数点にする。2^-64 より細かい分は捨てる。2^24 以上の大きさと数でないものは `None`。
fn wide(value: Real) -> Option<i128> {
    let bits = value.bits();
    let exponent = bits.wrapping_shr(23) & 0xff;
    if bits.wrapping_shl(1) == 0 || exponent == 0 {
        return Some(0);
    }
    if exponent > 150 {
        return None;
    }
    let size = i128::from(bits & 0x007f_ffff) | 0x0080_0000;
    let size = match exponent.checked_sub(86) {
        Some(up) => size.checked_shl(up)?,
        None => size.checked_shr(86_u32.checked_sub(exponent)?)?,
    };
    if bits & 0x8000_0000 == 0 { Some(size) } else { size.checked_neg() }
}

/// 64 ビットが小数の固定小数点の数を、半分は大きい方へ丸めた 16.16。
fn sixteenth(value: i128) -> Option<i64> {
    i64::try_from(value.checked_add(1 << 47)?.checked_shr(48)?).ok()
}

/// 元の絵の一つの向きの位置。装置の画素 (x, y) の位置は `x × by_x + y × by_y + origin` (64 ビットが小数の固定小数点)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Axis {
    /// 横の装置の画素あたり。
    by_x: i128,
    /// 縦の装置の画素あたり。
    by_y: i128,
    /// 装置の原点の位置。
    origin: i128,
}

/// 装置の画素と元の画素が一対一に並ぶ向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lined {
    /// 元の向きが、装置の縦に沿うか。
    upright: bool,
    /// 装置の座標が増えると元の位置が減るか。
    backward: bool,
}

impl Axis {
    /// 一対一に並ぶなら、その向き。
    fn lined(self) -> Option<Lined> {
        let (x, y) = (sixteenth(self.by_x)?, sixteenth(self.by_y)?);
        match (x, y) {
            (ONE, 0) => Some(Lined { upright: false, backward: false }),
            (0, ONE) => Some(Lined { upright: true, backward: false }),
            (x, 0) if x == -ONE => Some(Lined { upright: false, backward: true }),
            (0, y) if y == -ONE => Some(Lined { upright: true, backward: true }),
            _ => None,
        }
    }

    /// 装置の画素 `at` の位置。64 ビットが小数の固定小数点。
    fn exact(self, at: Spot2<u32>) -> Option<i128> {
        let across = self.by_x.checked_mul(i128::from(at.x))?;
        let down = self.by_y.checked_mul(i128::from(at.y))?;
        across.checked_add(down)?.checked_add(self.origin)
    }

    /// 最近傍が使う 16.16 の位置。行の最初の描く画素 `left` の位置を丸め、丸めた進みを足す。
    fn stepped_from(self, left: u32, at: Spot2<u32>) -> Option<i64> {
        let start = sixteenth(self.exact(Spot2 { x: left, y: at.y })?)?;
        let along = i64::from(at.x.checked_sub(left)?).checked_mul(sixteenth(self.by_x)?)?;
        start.checked_add(along)
    }

    /// 双線形が使う 16.16 の位置。丸めた原点と進みを、装置の原点から足し上げる。
    fn accumulated(self, at: Spot2<u32>) -> Option<i64> {
        let across = i64::from(at.x).checked_mul(sixteenth(self.by_x)?)?;
        let down = i64::from(at.y).checked_mul(sixteenth(self.by_y)?)?;
        sixteenth(self.origin)?.checked_add(across)?.checked_add(down)
    }

    /// 一対一の向きの 16.16 の位置。裏返した絵を平行移動で置いた位置。
    fn mirrored(self, lined: Lined, length: u32, at: Spot2<u32>) -> Option<i64> {
        let corner = if lined.backward { self.origin.checked_sub(i128::from(length).checked_shl(64)?)? } else { self.origin.checked_neg()? };
        let device = if lined.upright { at.y } else { at.x };
        i64::from(device).checked_mul(ONE)?.checked_sub(sixteenth(corner)?)
    }
}

/// 画素の拾い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// 一番近い画素を写す。
    Nearest,
    /// 囲む四つの画素を混ぜる。
    Bilinear,
}

/// 絵を置く描く先と、元の絵の大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// 整数で指定した描く先。
    pub dest: Boxed,
    /// 元の絵の大きさ。
    pub source: Size<u32>,
    /// 描く先に写す元の範囲。幅や高さが負なら、その向きに裏返る。
    pub taken: Boxed,
}

/// 回したり傾けたり裏返したりして置いた絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tilted {
    /// 描く先の四つの角 (1/16 画素)。
    corners: [(i32, i32); 4],
    /// 元の列の位置。
    across: Axis,
    /// 元の行の位置。
    down: Axis,
    /// 元の絵の大きさ。
    source: Size<u32>,
    /// 元の範囲の行の、最初の行と行の数。最近傍はこの外の行を拾う画素を描かない (列は範囲の外も読む。guest/gdipnr.golden)。
    rows: (i64, u64),
}

/// 元の一つの向きの番号と重み。裏返した向きは、番号を元の絵の向きに直す。
fn turned_back(position: i64, backward: bool, length: u32) -> Option<Blend> {
    let first = position.div_euclid(ONE);
    let [_, weight, ..] = position.to_le_bytes();
    if !backward {
        return Some(Blend { first, weight });
    }
    let last = i64::from(length).checked_sub(1)?.checked_sub(first)?;
    // 左右の重みを入れ替えても混ぜた値は同じ。重みが 0 の時は右の画素を使わない。
    match weight.checked_neg() {
        Some(_) => Some(Blend { first: last, weight }),
        None => Some(Blend { first: last.checked_sub(1)?, weight: weight.wrapping_neg() }),
    }
}

impl Tilted {
    /// 変換 `placing` で `setting` の描く先に絵を置く。裏返せない変換や、座標が 2^20 を超えるものは `None`。
    ///
    /// # 契約
    /// - 後: 描く画素は、描く先の角を 1/256 画素へ丸めて 1/16 画素へ切り上げた四角形の中。元の位置は、元の絵の画素から装置の画素への行列の逆 @proptest(sake_gdiplus_rules::paint::turned::tests::quarter_turns_copy_every_pixel_once)
    #[must_use]
    pub fn new(placing: &Matrix, Setting { dest: Boxed { x, y, width, height }, source, taken }: Setting) -> Option<Tilted> {
        let (sw, sh) = (i32::try_from(source.width).ok()?, i32::try_from(source.height).ok()?);
        if sw <= 0 || sh <= 0 || taken.width == 0 || taken.height == 0 {
            return None;
        }
        let zero = Real::ZERO;
        let (left, top) = (Real::from_int(x), Real::from_int(y));
        let (right, bottom) = (Real::from_int(x.checked_add(width)?), Real::from_int(y.checked_add(height)?));
        let mut corners = [(0, 0); 4];
        for (to, (cx, cy)) in corners.iter_mut().zip([(left, top), (right, top), (right, bottom), (left, bottom)]) {
            let Point { x, y } = placing.point(Point { x: cx, y: cy });
            if !x.abs().at_most(MOST) || !y.abs().at_most(MOST) {
                return None;
            }
            *to = (first_pixel(x * FINE), first_pixel(y * FINE));
        }
        let (by_x, by_y) = (Real::from_int(width) / Real::from_int(taken.width), Real::from_int(height) / Real::from_int(taken.height));
        let stretched = Matrix::of([by_x, zero, zero, by_y, left - Real::from_int(taken.x) * by_x, top - Real::from_int(taken.y) * by_y]);
        let [a, b, c, d, dx, dy] = stretched.multiplied(placing, Order::Append).inverted()?.elements();
        let across = Axis { by_x: wide(a)?, by_y: wide(c)?, origin: wide(dx)? };
        let down = Axis { by_x: wide(b)?, by_y: wide(d)?, origin: wide(dy)? };
        let far = taken.y.checked_add(taken.height)?;
        let rows = (i64::from(taken.y.min(far)), u64::from(taken.height.unsigned_abs()));
        Some(Tilted { corners, across, down, source, rows })
    }

    /// 装置の画素と元の画素が一対一に並ぶか (四分の一の回転と裏返し)。
    fn one_to_one(&self) -> bool {
        matches!((self.across.lined(), self.down.lined()), (Some(across), Some(down)) if across.upright != down.upright)
    }

    /// 元の列と行が装置の軸に沿うか (四分の一の回転と、裏返しと、拡大縮小)。
    ///
    /// # 契約
    /// - 後: 軸に沿う変換なら true @proptest(sake_gdiplus_rules::paint::turned::tests::quarter_turns_keep_the_axes)
    #[must_use]
    pub fn square(&self) -> bool {
        let still = |step: i128| sixteenth(step) == Some(0);
        still(self.across.by_y) && still(self.down.by_x) || still(self.across.by_x) && still(self.down.by_y)
    }

    /// 描く四角形。
    fn shape(&self) -> Shape {
        Shape::of(&self.corners, ROUGH)
    }

    /// 大きさ `size` の絵に塗ると届く所。
    #[must_use]
    pub fn reach(&self, size: Size<u32>) -> Reach {
        let pick = |of: fn(&(i32, i32)) -> i32| {
            let mut values = self.corners.iter().map(of);
            let first = values.next();
            values.fold(first.zip(first), |held, value| held.map(|(low, high)| (low.min(value), high.max(value))))
        };
        let Some(((left, right), (top, bottom))) = pick(|(x, _)| *x).zip(pick(|(_, y)| *y)) else { return Reach::Outside };
        let pixels = |sixteenths: i32| Real::from_int(sixteenths) / FINE;
        let (x, y) = (pixels(left), pixels(top));
        let bounds = [x, y, pixels(right) - x, pixels(bottom) - y];
        if sighted(bounds, size) { Reach::Touches(Some(Cover::Shape(self.shape()))) } else { Reach::Outside }
    }

    /// 行 `line` の画素 `columns` が拾う元の画素。描く四角形の外の画素は `None`。
    ///
    /// # 契約
    /// - 後: 画素ごとの拾う元の画素。一対一に並ぶ向きは、裏返した絵の平行移動 @proptest(sake_gdiplus_rules::paint::turned::tests::quarter_turns_copy_every_pixel_once)
    #[must_use]
    pub fn taps(&self, line: Line, columns: std::ops::Range<u32>, filter: Filter) -> Vec<Option<Tap>> {
        let strip = self.shape().strip(line);
        let drawn = strip.columns();
        let lined = self.across.lined().zip(self.down.lined()).filter(|_| self.one_to_one());
        columns
            .map(|x| {
                let inside = drawn.contains(&x) && x.checked_sub(drawn.start).and_then(|offset| usize::try_from(offset).ok()).and_then(|offset| strip.counts.get(offset)).is_some_and(|count| *count != 0);
                let banded = |tap: &Tap| match tap {
                    Tap::Copy(Source { row, .. }) => row.checked_sub(self.rows.0).and_then(|below| u64::try_from(below).ok()).is_some_and(|below| below < self.rows.1),
                    Tap::Mix(_) => true,
                };
                inside.then(|| self.tap(drawn.start, Spot2 { x, y: line.y }, (lined, filter))).flatten().filter(banded)
            })
            .collect()
    }

    /// 行の最初の描く画素が `left` の時の、装置の画素 `at` が拾う元の画素。
    fn tap(&self, left: u32, at: Spot2<u32>, (lined, filter): (Option<(Lined, Lined)>, Filter)) -> Option<Tap> {
        let Size { width, height } = self.source;
        match (lined, filter) {
            (Some((across, down)), Filter::Nearest) => {
                let column = self.across.mirrored(across, width, at)?.checked_add(ONE / 2)?.div_euclid(ONE);
                let row = self.down.mirrored(down, height, at)?.checked_add(ONE / 2)?.div_euclid(ONE);
                let back = |index: i64, backward: bool, length: u32| if backward { i64::from(length).checked_sub(1)?.checked_sub(index) } else { Some(index) };
                Some(Tap::Copy(Source { column: back(column, across.backward, width)?, row: back(row, down.backward, height)? }))
            }
            (Some((across, down)), Filter::Bilinear) => Some(Tap::Mix(Cross {
                across: turned_back(self.across.mirrored(across, width, at)?, across.backward, width)?,
                down: turned_back(self.down.mirrored(down, height, at)?, down.backward, height)?,
                down_first: across.upright,
            })),
            (None, Filter::Nearest) => {
                let index = |axis: Axis| Some(axis.stepped_from(left, at)?.checked_add(ONE / 2)?.div_euclid(ONE));
                Some(Tap::Copy(Source { column: index(self.across)?, row: index(self.down)? }))
            }
            (None, Filter::Bilinear) => Some(Tap::Mix(Cross {
                across: turned_back(self.across.accumulated(at)?, false, width)?,
                down: turned_back(self.down.accumulated(at)?, false, height)?,
                down_first: false,
            })),
        }
    }
}
