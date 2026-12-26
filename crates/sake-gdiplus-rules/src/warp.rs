//! 絵の筆を回したり拡大したりして塗るときの、画素の拾い方。
//!
//! GDI+ は、描く先の画素 (x, y) の絵の中の位置を 16.16 の固定小数点の整数で求め、周りの 4 画素を 8 ビットの重みで混ぜる
//! (gdiplus.dll の `DpOutputBilinearSpan_MMX`)。補間の仕方の指定は効かない。

use crate::matrix::Matrix;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

/// 固定小数点の一。
const ONE: Real = Real::from_bits(0x4780_0000);
/// 行列の要素の大きさの、固定小数点で計算できる下の端と上の端。
const LOWEST: Real = Real::from_bits(0xc700_0000);
/// 上の端。
const HIGHEST: Real = Real::from_bits(0x46ff_fe00);
/// 重みの丸めに足す、一画素の重みの半分。
const HALF_WEIGHT: i32 = 128;

/// 描く先の画素から絵の中の位置への、固定小数点の写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warp {
    /// x が 1 増えるときに進む (横, 縦)。
    right: (i32, i32),
    /// y が 1 増えるときに進む (横, 縦)。
    down: (i32, i32),
    /// 画素 (0, 0) の位置 (横, 縦)。
    origin: (i32, i32),
}

/// 絵の中の位置の、左上の画素と、その右と下の画素への重み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 左上の画素の横の番号。
    pub column: i32,
    /// 左上の画素の縦の番号。
    pub row: i32,
    /// 右の画素の重み (256 分の)。
    pub across: u8,
    /// 下の画素の重み (256 分の)。
    pub down: u8,
}

/// 混ぜる 4 画素の、不透明度を掛けた色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// 上の左と右。
    pub upper: [u32; 2],
    /// 下の左と右。
    pub lower: [u32; 2],
}

impl Warp {
    /// 絵の中の位置を描く先へ写す行列 `placed` の写し。
    ///
    /// # 契約
    /// - 拒む: 裏返せない行列と、裏返した行列の要素が固定小数点に入らない大きさの行列は `None`
    /// - 後: 裏返した行列の要素を 65536 倍して一番近い整数にした写し @test(sake::guests gdipwarp::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 行列はゲストの値でどの値でも
    #[must_use]
    pub fn of(placed: &Matrix) -> Option<Warp> {
        let [m11, m12, m21, m22, dx, dy] = placed.inverted()?.elements();
        let fixed = |value: Real| (!value.below(LOWEST) && !HIGHEST.below(value)).then(|| (value * ONE + Real::HALF).floored());
        Some(Warp { right: (fixed(m11)?, fixed(m12)?), down: (fixed(m21)?, fixed(m22)?), origin: (fixed(dx)?, fixed(dy)?) })
    }

    /// 描く先の画素 `(x, y)` の絵の中の位置。
    ///
    /// # 契約
    /// - 後: 32 ビットの整数で足して回り込む位置。重みは小数の上の 8 ビット @test(sake::guests gdipwarp::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub fn spot(&self, at: Point<u32>) -> Spot {
        let Point { x, y } = at;
        let along = |(right, down, origin): (i32, i32, i32)| x.cast_signed().wrapping_mul(right).wrapping_add(y.cast_signed().wrapping_mul(down)).wrapping_add(origin);
        let across = along((self.right.0, self.down.0, self.origin.0));
        let down = along((self.right.1, self.down.1, self.origin.1));
        let weight = |at: i32| at.to_le_bytes()[1];
        Spot { column: across >> 16, row: down >> 16, across: weight(across), down: weight(down) }
    }
}

impl Quad {
    /// 重み `spot` で混ぜた色。
    ///
    /// # 契約
    /// - 後: 色の成分ごとに、上と下の二つを横の重みで混ぜてから縦の重みで混ぜる。混ぜるたびに一番近い整数にする
    ///   @test(sake::guests gdipwarp::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色はどの値でも
    #[must_use]
    pub fn blended(&self, spot: Spot) -> u32 {
        let mix = |from: u8, to: u8, weight: u8| {
            let step = i32::from(to).saturating_sub(i32::from(from)).saturating_mul(i32::from(weight)).saturating_add(HALF_WEIGHT) >> 8;
            from.wrapping_add(step.to_le_bytes()[0])
        };
        let [upper_left, upper_right] = self.upper.map(u32::to_le_bytes);
        let [lower_left, lower_right] = self.lower.map(u32::to_le_bytes);
        let mut color = [0_u8; 4];
        for (at, part) in color.iter_mut().enumerate() {
            let of = |pixel: [u8; 4]| pixel.get(at).copied().absent(Absent::PastEnd, 0);
            let above = mix(of(upper_left), of(upper_right), spot.across);
            let below = mix(of(lower_left), of(lower_right), spot.across);
            *part = mix(above, below, spot.down);
        }
        u32::from_le_bytes(color)
    }
}

#[cfg(test)]
mod tests;
