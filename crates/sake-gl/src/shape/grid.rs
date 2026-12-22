//! 窓の座標と、画素を決める格子 (1/256 画素)。kikizake の opengl の tie-*・persp-*、Windows 実機。

use crate::number::{narrow, real, whole};
use crate::shape::smooth::{BIAS, Place};
use crate::state::{Area, Viewport};

/// 窓の座標を 1/256 画素で数えたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sub(pub i64);

impl Sub {
    /// 列か行 `at` の画素の中心。
    ///
    /// # 契約
    /// - 後: 画素の左下の端から 128 @test(centers_and_pixels_agree)
    ///
    /// 篩型で絞らない: どの列でも (端で止める)
    #[must_use]
    #[flux_rs::spec(fn(i64) -> Sub)]
    pub const fn center(at: i64) -> Sub {
        Sub(at.saturating_mul(256).saturating_add(128))
    }

    /// 含まれる画素の列か行。
    ///
    /// # 契約
    /// - 後: 小さい方の画素の端へ寄せた番号 @test(centers_and_pixels_agree) @kani(gl_shape_cells)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self) -> i64)]
    pub const fn pixel(self) -> i64 {
        self.0 >> 8
    }

    /// `from` からの長さ。
    ///
    /// # 契約
    /// - 後: 引いた差 (1/256 画素) @test(centers_and_pixels_agree)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, Sub) -> i64)]
    pub const fn past(self, from: Sub) -> i64 {
        self.0.saturating_sub(from.0)
    }
}

/// 長さ `length` (1/256 画素) の、画素の数。
///
/// # 契約
/// - 後: 256 で割った単精度の値 @test(centers_and_pixels_agree)
///
/// 篩型で絞らない: どの長さでも
#[must_use]
#[flux_rs::spec(fn(i64) -> f32)]
pub fn pixels(length: i64) -> f32 {
    narrow(real(length)) / 256.0
}

/// 整数の割り算 `value / by` を最も近い整数にする。
///
/// # 契約
/// - 拒む: `by` が 0 以下なら 0
/// - 後: 最も近い整数。ちょうど半分は偶数 @test(halves_go_to_the_even_number)
///
/// 篩型で絞らない: どの整数でも
#[must_use]
#[flux_rs::spec(fn(i64, i64) -> i64)]
pub fn divided(value: i64, by: i64) -> i64 {
    if by <= 0 {
        return 0;
    }
    let low = value.checked_div_euclid(by).unwrap_or(0);
    let rest = value.checked_rem_euclid(by).unwrap_or(0);
    low.saturating_add(match rest.saturating_mul(2).cmp(&by) {
        core::cmp::Ordering::Less => 0,
        core::cmp::Ordering::Greater => 1,
        core::cmp::Ordering::Equal => low & 1,
    })
}

/// 窓の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 左から。
    pub x: Sub,
    /// 下から。
    pub y: Sub,
}

/// 切り取りの座標を窓の座標にするもの (glViewport・glDepthRange)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// 左下。
    pub origin: [f64; 2],
    /// 幅と高さ。
    pub size: [f64; 2],
    /// 窓。
    area: Area,
    /// 面の高さ。
    height: u32,
    /// 奥行きの倍率と、足す値。
    slope: [f32; 2],
}

impl Window {
    /// 高さ `height` の面の、状態 `viewport` の窓。
    ///
    /// # 契約
    /// - 後: 窓の左下と大きさ、奥行きの範囲の半分と中央 @test(corners_land_on_the_grid)
    ///
    /// 篩型で絞らない: どの高さでも
    #[must_use]
    #[flux_rs::spec(fn(&Viewport, u32) -> Window)]
    pub fn new(viewport: &Viewport, height: u32) -> Window {
        let area = viewport.area;
        let [near, far] = viewport.depth.map(f64::from);
        Window { area, height, origin: [f64::from(area.x), f64::from(area.y)], size: [f64::from(area.width), f64::from(area.height)], slope: [narrow((far - near) / 2.0), narrow(f64::midpoint(near, far))] }
    }

    /// 切り取りの座標 `clip` を w で割った座標。
    ///
    /// # 契約
    /// - 後: x・y・z に w の逆数を掛けた単精度の値。w が 0 なら 0 @test(corners_land_on_the_grid)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    #[flux_rs::spec(fn([f32; 4]) -> [f32; 3])]
    pub fn divide([x, y, z, w]: [f32; 4]) -> [f32; 3] {
        let inverse = if w == 0.0 { 0.0 } else { 1.0 / w };
        [x * inverse, y * inverse, z * inverse]
    }

    /// 切り取りの座標 `clip` の、窓の座標。
    ///
    /// # 契約
    /// - 後: 倍精度で計算した、左からと下からの長さ @test(corners_land_on_the_grid)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 4]) -> [f64; 2])]
    pub fn place(&self, clip: [f32; 4]) -> [f64; 2] {
        let ([x, y, _], [left, bottom], [width, height]) = (Window::divide(clip), self.origin, self.size);
        [(f64::from(x) + 1.0) * width / 2.0 + left, (f64::from(y) + 1.0) * height / 2.0 + bottom]
    }

    /// 切り取りの座標 `clip` の、窓の左上からの点。
    ///
    /// # 契約
    /// - 後: [`Place::new`] の点 @test(corners_land_on_the_grid)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 4]) -> Place)]
    pub fn biased(&self, clip: [f32; 4]) -> Place {
        Place::new(clip, self.area, self.height)
    }

    /// 切り取りの座標 `clip` の、格子の点。
    ///
    /// # 契約
    /// - 後: [`Window::biased`] の点を、1/256 画素で左からと下から数えたもの @test(corners_land_on_the_grid)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 4]) -> Spot)]
    pub fn spot(&self, clip: [f32; 4]) -> Spot {
        let place = self.biased(clip);
        let count = |at: f32| whole(f64::from(at - BIAS) * 256.0);
        Spot { x: Sub(count(place.x)), y: Sub(i64::from(self.height).saturating_mul(256).saturating_sub(count(place.y))) }
    }

    /// w で割った奥行き `z` の、窓の奥行き。
    ///
    /// # 契約
    /// - 後: 奥行きの範囲へ移した単精度の値 @test(corners_land_on_the_grid)
    ///
    /// 篩型で絞らない: どの奥行きでも
    #[must_use]
    #[flux_rs::spec(fn(&Self, f32) -> f32)]
    pub fn depth(&self, z: f32) -> f32 {
        let [scale, center] = self.slope;
        z * scale + center
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{Spot, Sub, Window, divided, pixels};
    use crate::shape::smooth::{BIAS, Place};
    use crate::state::{Area, Viewport};

    #[test]
    fn centers_and_pixels_agree() {
        assert_eq!([-1, 0, 3].map(|at| (Sub::center(at).0, Sub::center(at).pixel())), [(-128, -1), (128, 0), (896, 3)]);
        assert_eq!((Sub(300).past(Sub(-100)), pixels(384), pixels(-64)), (400, 1.5, -0.25));
    }

    #[test]
    fn halves_go_to_the_even_number() {
        assert_eq!([5, 7, -5, -7, 6].map(|value| divided(value, 2)), [2, 4, -2, -4, 3]);
        assert_eq!((divided(-10, 4), divided(9, 4), divided(11, 4), divided(1, 0)), (-2, 2, 3, 0));
    }

    #[test]
    fn corners_land_on_the_grid() {
        let window = Window::new(&Viewport { area: Area { x: 2, y: 4, width: 16, height: 8 }, depth: [0.0, 1.0] }, 20);
        assert_eq!(window.place([1.0, -1.0, 0.0, 2.0]), [14.0, 6.0]);
        // 端は 1/256 だけ内側。
        assert_eq!(window.spot([1.0, -1.0, 0.0, 1.0]), Spot { x: Sub(18 * 256 - 1), y: Sub(4 * 256 + 1) });
        assert_eq!(window.biased([1.0, -1.0, 0.0, 1.0]), Place { x: BIAS + 18.0 - 1.0 / 256.0, y: BIAS + 16.0 - 1.0 / 256.0 });
        assert_eq!((window.depth(-1.0), window.depth(0.5)), (0.0, 0.75));
        assert_eq!([4.0, 0.0].map(|w| Window::divide([1.0, 2.0, 3.0, w])), [[0.25, 0.5, 0.75], [0.0; 3]]);
    }
}
