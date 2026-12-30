//! glu32 の計算: 投影の行列、座標の変換、誤りと実装の文字列。
//!
//! 行列は GL の並び (列ごと) の 16 個の数。行列を掛けるのは opengl32 なので、ここは値を作るだけ。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::component::Component;

mod view;

pub use strings::GluString;
pub use view::View;
#[cfg(test)]
use view::settled;
mod strings;

pub mod calls;
pub mod quadric;
pub mod scale;

#[cfg(test)]
mod tests;

/// 列ごとの 4x4 の行列。
pub type Columns = [f64; 16];

/// 投影の引数 (gluPerspective)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// 上下の画角 (度)。
    pub fovy: f64,
    /// 幅の、高さに対する比。
    pub aspect: f64,
    /// 手前の面。
    pub near: f64,
    /// 奥の面。
    pub far: f64,
}

/// 画角の半分の正弦と余弦。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// 正弦。
    pub sine: f64,
    /// 余弦。
    pub cosine: f64,
}

impl Lens {
    /// 画角の半分のラジアン (Windows の glu32 の計算の順)。
    ///
    /// # 契約
    /// - 後: 画角を 2 で割り、π を掛け、180 で割った値 @test(a_flat_lens_has_no_matrix)
    #[must_use]
    #[flux_rs::spec(fn(Lens) -> f64)]
    pub const fn radians(self) -> f64 {
        self.fovy / 2.0 * core::f64::consts::PI / 180.0
    }

    /// 投影の行列。
    ///
    /// # 契約
    /// - 拒む: 手前と奥が同じ、比が 0、画角の正弦が 0 なら `None` @test(a_flat_lens_has_no_matrix)
    /// - 後: `turn` の余接と手前・奥の行列 @test(sake::guests glumatrix::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Lens, Turn) -> Option<Columns>)]
    pub fn matrix(self, Turn { sine, cosine }: Turn) -> Option<Columns> {
        let Lens { aspect, near, far, .. } = self;
        let depth = far - near;
        if depth == 0.0 || sine == 0.0 || aspect == 0.0 {
            return None;
        }
        let cotangent = cosine / sine;
        Some([cotangent / aspect, 0.0, 0.0, 0.0, 0.0, cotangent, 0.0, 0.0, 0.0, 0.0, -(far + near) / depth, -1.0, 0.0, 0.0, -2.0 * near * far / depth, 0.0])
    }
}

/// 長さを 1 にした向き。長さが 0 ならそのまま。
///
/// # 契約
/// - 後: 単精度で長さを求めて割った向き @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn([f32; 3]) -> [f32; 3])]
fn unit([x, y, z]: [f32; 3]) -> [f32; 3] {
    let length = libm::sqrt(f64::from(x * x + y * y + z * z)).number();
    if length == 0.0 { [x, y, z] } else { [x / length, y / length, z / length] }
}

/// 外積。
///
/// # 契約
/// - 後: `a` と `b` の外積 @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn([f32; 3], [f32; 3]) -> [f32; 3])]
fn cross([ax, ay, az]: [f32; 3], [bx, by, bz]: [f32; 3]) -> [f32; 3] {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// 視点の引数 (gluLookAt)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// 目の位置。
    pub eye: [f64; 3],
    /// 見る位置。
    pub center: [f64; 3],
    /// 上の向き。
    pub up: [f64; 3],
}

impl Camera {
    /// 目の向きに回す行列 (この後で目の位置の逆へ動かす)。
    ///
    /// # 契約
    /// - 後: 単精度で作った前・横・上の行列 @test(sake::guests glumatrix::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Camera) -> [f32; 16])]
    pub fn turn(self) -> [f32; 16] {
        let Camera { eye: [ex, ey, ez], center: [cx, cy, cz], up: [ux, uy, uz] } = self;
        let forward = unit([cx - ex, cy - ey, cz - ez].map(Component::number));
        let side = unit(cross(forward, [ux, uy, uz].map(Component::number)));
        let [ux, uy, uz] = cross(side, forward);
        let [sx, sy, sz] = side;
        let [fx, fy, fz] = forward;
        [sx, ux, -fx, 0.0, sy, uy, -fy, 0.0, sz, uz, -fz, 0.0, 0.0, 0.0, 0.0, 1.0]
    }
}

/// 窓の大きさと左下 (glViewport の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    /// 左下の x。
    pub x: i32,
    /// 左下の y。
    pub y: i32,
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 選ぶ範囲 (gluPickMatrix)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    /// 中心の x。
    pub x: f64,
    /// 中心の y。
    pub y: f64,
    /// 幅。
    pub width: f64,
    /// 高さ。
    pub height: f64,
}

impl Region {
    /// 範囲に大きさがあるか。無ければ gluPickMatrix は窓も読まずに何もしない。
    ///
    /// # 契約
    /// - 後: 幅と高さがどちらも正 @test(an_empty_region_picks_nothing)
    #[must_use]
    #[flux_rs::spec(fn(Region) -> bool)]
    pub fn has_area(self) -> bool {
        !(self.width <= 0.0 || self.height <= 0.0)
    }

    /// 範囲を窓いっぱいに広げる、移動と倍率。
    ///
    /// # 契約
    /// - 後: 移動してから伸ばすと範囲の中心が原点になる単精度の値 @test(sake::guests glumatrix::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Region, Port) -> ([f32; 3], [f32; 3]))]
    pub fn steps(self, port: Port) -> ([f32; 3], [f32; 3]) {
        let shift = |size: i32, at: f64, from: i32, wide: f64| ((f64::from(size) - 2.0 * (at - f64::from(from))) / wide).number();
        let grow = |size: i32, wide: f64| (f64::from(size) / wide).number();
        let move_by = [shift(port.width, self.x, port.x, self.width), shift(port.height, self.y, port.y, self.height), 0.0];
        (move_by, [grow(port.width, self.width), grow(port.height, self.height), 1.0])
    }
}
