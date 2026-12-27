//! 射影と視点の行列、画面の座標への射影とその逆。

use sake_num::{Absent, OrAbsent};
use sake_float::{Angle, Floats, Raised, Single, Wide};
use crate::matrix::{Inverse, Matrix, identity, inverse, multiply};
use crate::vector::{Route, coord3, normalize3};

/// 0.5。
const HALF: u32 = 0x3F00_0000;
/// 2。
const TWO: u32 = 0x4000_0000;

/// 座標系の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// 左手系 (奥が +z)。
    Left,
    /// 右手系 (奥が -z)。
    Right,
}

impl Hand {
    /// 左手系ならそのまま、右手系なら符号を変えた値。
    ///
    /// # 契約
    /// - 後: 左手系ならそのまま、右手系なら符号を変えた値 @test(sake::guests dxmath::the_default_host_matches_windows)
    fn towards(self, value: Single) -> Single {
        value.negated_if(self == Hand::Right)
    }

    /// 左手系なら符号を変えた値、右手系ならそのまま。
    ///
    /// # 契約
    /// - 後: 左手系なら符号を変えた値、右手系ならそのまま @test(sake::guests dxmath::the_default_host_matches_windows)
    fn behind(self, value: Wide) -> Wide {
        match self {
            Hand::Left => -value,
            Hand::Right => value,
        }
    }

    /// 左手系なら `a` - `b`、右手系なら `b` - `a`。
    ///
    /// # 契約
    /// - 後: 左手系なら a - b、右手系なら b - a @test(sake::guests dxmath::the_default_host_matches_windows)
    fn difference(self, a: Single, b: Single) -> Wide {
        match self {
            Hand::Left => a.wide() - b,
            Hand::Right => b.wide() - a,
        }
    }
}

/// 奥行きの範囲 (近い面と遠い面)。
#[derive(Clone, Copy, Debug)]
pub struct Depth {
    /// 近い面。
    pub near: Single,
    /// 遠い面。
    pub far: Single,
}

impl Depth {
    /// 透視の、奥行きの倍率と平行移動。
    ///
    /// # 契約
    /// - 後: 透視の、奥行きの倍率と平行移動 @test(sake::guests dxmath::the_default_host_matches_windows)
    fn perspective(self, hand: Hand) -> (Single, Single) {
        let Depth { near, far } = self;
        let across = match hand {
            Hand::Left => far.wide() - near.wide(),
            Hand::Right => near.wide() - far.wide(),
        };
        let scale = (far.wide() / across).single();
        (scale, (hand.behind(scale.wide()) * near).single())
    }

    /// 平行な射影の、奥行きの倍率と平行移動。
    ///
    /// # 契約
    /// - 後: 平行な射影の、奥行きの倍率と平行移動 @test(sake::guests dxmath::the_default_host_matches_windows)
    fn parallel(self, hand: Hand) -> (Single, Single) {
        let Depth { near, far } = self;
        let one = near.like(sake_float::ONE).wide();
        let scale = (one / hand.difference(far, near)).single();
        (scale, (hand.behind(scale.wide()) * near).single())
    }
}

/// 近い面の、一つの軸の端から端まで。
#[derive(Clone, Copy, Debug)]
pub struct Span {
    /// 左か下の端。
    pub low: Single,
    /// 右か上の端。
    pub high: Single,
}

/// 透視の射影の行列 (`x`・`y` は軸の倍率、`skew` は中心のずれ)。
///
/// # 契約
/// - 後: 軸の倍率を対角に、中心のずれを 2 行に、奥行きの倍率と平行移動を 2 行と 3 行に置いた行列 @test(sake::guests dxmath::the_default_host_matches_windows)
fn perspective_axes(floats: Floats, hand: Hand, [x, y]: [Single; 2], [skew_x, skew_y]: [Single; 2], depth: Depth) -> Matrix {
    let (scale, shift) = depth.perspective(hand);
    let o = floats.zero();
    [[x, o, o, o], [o, y, o, o], [skew_x, skew_y, scale, hand.towards(floats.one())], [o, o, shift, o]]
}

/// 近い面の幅と高さで決める透視の射影。
///
/// # 契約
/// - 後: 幅と高さで決める透視の射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_sized(floats: Floats, hand: Hand, [width, height]: [Single; 2], depth: Depth) -> Matrix {
    let near = depth.near.wide();
    let twice = near + near;
    let axes = [(twice / width.wide()).single(), (twice / height.wide()).single()];
    perspective_axes(floats, hand, axes, [floats.zero(); 2], depth)
}

/// 縦の視野の角と縦横の比で決める透視の射影。
///
/// # 契約
/// - 後: 縦の視野の角と縦横の比で決める透視の射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_fov(floats: Floats, hand: Hand, fov: Single, aspect: Single, depth: Depth) -> Matrix {
    let (sin, cos) = (fov.wide() * floats.single(HALF).wide()).sin_cos(Angle::First);
    let cos = cos.stored();
    let y = (cos / sin.stored()).stored();
    let axes = [(y / aspect).single(), y.single()];
    perspective_axes(floats, hand, axes, [floats.zero(); 2], depth)
}

/// 近い面の横と縦の範囲で決める透視の射影。
///
/// # 契約
/// - 後: 横と縦の範囲で決める透視の射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_sides(floats: Floats, hand: Hand, [across, upward]: [Span; 2], depth: Depth) -> Matrix {
    let near = depth.near.wide();
    let twice = near + near;
    let one = floats.one().wide();
    let axis = |Span { low, high }: Span| {
        let size = (one / (high.wide() - low)).stored();
        let skew = (low.wide() + high) * size;
        ((twice * size).single(), match hand { Hand::Left => -skew, Hand::Right => skew }.single())
    };
    let (x, skew_x) = axis(across);
    let (y, skew_y) = axis(upward);
    perspective_axes(floats, hand, [x, y], [skew_x, skew_y], depth)
}

/// 幅と高さで決める平行な射影。
///
/// # 契約
/// - 後: 幅と高さで決める平行な射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn parallel_sized(floats: Floats, hand: Hand, [width, height]: [Single; 2], depth: Depth) -> Matrix {
    let two = floats.single(TWO).wide();
    let (x, y) = ((two / width).single(), (two / height).single());
    let (scale, shift) = depth.parallel(hand);
    let (o, i) = (floats.zero(), floats.one());
    [[x, o, o, o], [o, y, o, o], [o, o, scale, o], [o, o, shift, i]]
}

/// 横と縦の範囲で決める平行な射影。
///
/// # 契約
/// - 後: 横と縦の範囲で決める平行な射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn parallel_sides(floats: Floats, hand: Hand, [across, upward]: [Span; 2], depth: Depth) -> Matrix {
    let (one, two) = (floats.one().wide(), floats.single(TWO).wide());
    let axis = |Span { low, high }: Span| {
        let size = (one / (high.wide() - low)).stored();
        ((two * size).single(), (-((low.wide() + high) * size)).single())
    };
    let (x, shift_x) = axis(across);
    let (y, shift_y) = axis(upward);
    let (scale, shift) = depth.parallel(hand);
    let (o, i) = (floats.zero(), floats.one());
    [[x, o, o, o], [o, y, o, o], [o, o, scale, o], [shift_x, shift_y, shift, i]]
}

/// 外積 (成分ごとに x87 で求めて単精度へ丸める)。
///
/// # 契約
/// - 後: 二つのベクトルの外積 @test(sake::guests dxnear::the_default_host_matches_windows)
fn cross(a: [Single; 3], b: [Single; 3]) -> [Single; 3] {
    let ([ax, ay, az], [bx, by, bz]) = (a, b);
    [
        (ay * bz.wide() - az.wide() * by).single(),
        (az.wide() * bx - ax.wide() * bz).single(),
        (ax.wide() * by - ay * bx.wide()).single(),
    ]
}

/// 視点 `eye` から `at` を見る行列。
///
/// # 契約
/// - 後: 視点を原点に、見る向きを z 軸に置く行列 @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn look_at(floats: Floats, hand: Hand, eye: [Single; 3], at: [Single; 3], up: [Single; 3]) -> Matrix {
    let ([ex, ey, ez], [ax, ay, az]) = (eye, at);
    let forward = match hand {
        Hand::Left => [ax.wide() - ex, ay.wide() - ey, az.wide() - ez],
        Hand::Right => [ex.wide() - ax, ey.wide() - ay, ez.wide() - az],
    }
    .map(Wide::single);
    let z = normalize3(floats, forward);
    let x = normalize3(floats, cross(up, z));
    let y = cross(z, x);
    let [ex, ey, ez] = eye.map(Single::wide);
    let shift = |axis: [Single; 3]| {
        let [a, b, c] = axis.map(Single::wide);
        (-((a * ex + b * ey) + c * ez)).single()
    };
    let shifts = [shift(x), shift(y), shift(z)];
    let ([xx, xy, xz], [yx, yy, yz], [zx, zy, zz], [sx, sy, sz]) = (x, y, z, shifts);
    let (o, i) = (floats.zero(), floats.one());
    [[xx, yx, zx, o], [xy, yy, zy, o], [xz, yz, zz, o], [sx, sy, sz, i]]
}

#[cfg(test)]
mod tests;

mod viewport;

pub use viewport::{Irreversible, Placed, Viewport, ViewportWords, project, unproject};
