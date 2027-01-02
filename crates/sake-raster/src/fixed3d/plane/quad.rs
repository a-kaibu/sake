//! 横に並ぶ四つの画素の値を、一度に求める。演算の順は一画素ずつ ([`Spot`]) と同じで、値は 1 ビットも変わらない。

use wide::{f32x4, f64x4};

use super::*;

impl Plane {
    /// 四つの位置の値。縦は同じ。
    ///
    /// # 契約
    /// - 後: 各段が [`Plane::at`] の値 @test(four_pixels_read_the_planes_as_one_pixel_does)
    fn at4(&self, across_at: f32x4, y: f32) -> f32x4 {
        let [across, down] = self.slope;
        f32x4::splat(self.constant + down * y) + f32x4::splat(across) * across_at
    }
}

/// 四つの値を倍精度へ。
fn widened(values: f32x4) -> f64x4 {
    let [a, b, c, d] = values.to_array();
    f64x4::from([f64::from(a), f64::from(b), f64::from(c), f64::from(d)])
}

/// 横に並ぶ四つの画素の、段が読む値の元。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Spots<'a> {
    /// 値の元。
    surface: &'a Slopes,
    /// 画素の中心の横。
    across: f32x4,
    /// 画素の中心の縦。
    down: f32,
    /// 同次の座標の逆数の補間した値。割らないなら 1。
    rhw: f32x4,
}

impl Slopes {
    /// 描く範囲の画素の、横 `column` から四つ、縦 `row` の画素 ([`Slopes::spot`] と同じ数え方)。
    ///
    /// # 契約
    /// - 前: `column` は 65532 以下 @caller
    /// - 後: 各段が [`Slopes::spot`] の画素 @test(four_pixels_read_the_planes_as_one_pixel_does)
    pub(in crate::fixed3d) fn spots(&self, [column, row]: [u16; 2]) -> Spots<'_> {
        let first = f32::from(column);
        let across = f32x4::from([first, first + 1.0, first + 2.0, first + 3.0]) + f32x4::splat(0.5);
        let down = f32::from(row) + 0.5;
        let rhw = if self.near == Near::Even { f32x4::ONE } else { self.planes.rhw().at4(across, down) };
        Spots { surface: self, across, down, rhw }
    }
}

impl Spots<'_> {
    /// 頂点の色。赤・緑・青・アルファの順で、それぞれ四画素分。
    ///
    /// # 契約
    /// - 後: 各画素が [`Varied::diffuse`] の値 @test(four_pixels_read_the_planes_as_one_pixel_does)
    pub(in crate::fixed3d) fn diffuse(&self) -> [f32x4; 4] {
        if let Some([red, green, blue, alpha]) = self.surface.flat {
            return [f32x4::splat(red), f32x4::splat(green), f32x4::splat(blue), f32x4::splat(alpha)];
        }
        let weight = match self.surface.near {
            Near::Even => f32x4::ONE,
            Near::Divided => self.rhw,
            Near::Scaled => f32x4::ONE / self.rhw,
        };
        let value = |plane: Plane| {
            let value = plane.at4(self.across, self.down);
            match self.surface.near {
                Near::Even => value,
                Near::Divided => value / weight,
                Near::Scaled => value * weight,
            }
        };
        let [red, green, blue, alpha] = self.surface.planes.diffuse();
        [value(red), value(green), value(blue), value(alpha)]
    }

    /// 段 `stage` の横と縦の座標。
    ///
    /// # 契約
    /// - 後: 各画素が [`Varied::coordinates`] の値 @test(four_pixels_read_the_planes_as_one_pixel_does)
    pub(in crate::fixed3d) fn coordinates(&self, stage: usize) -> [f64x4; 2] {
        let scale = if self.surface.near == Near::Even { f32x4::ONE } else { f32x4::ONE / self.rhw };
        let [u, v, q] = self.surface.planes.coordinates_of(stage);
        let [u, v] = [u, v].map(|plane| widened(plane.at4(self.across, self.down) * scale));
        if q == self.surface.planes.rhw() && self.surface.near != Near::Even {
            return [u, v];
        }
        let q = widened(q.at4(self.across, self.down) * scale);
        [u / q, v / q]
    }
}

#[cfg(test)]
mod tests;
