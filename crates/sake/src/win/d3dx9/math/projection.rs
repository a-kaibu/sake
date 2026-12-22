//! 射影と視点の行列、画面の座標への射影とその逆。

use crate::win::float::{Angle, Floats, Raised, Single, Wide};
use super::matrix::{Inverse, Matrix, identity, inverse, multiply};
use super::vector::{Route, coord3, normalize3};

/// 0.5。
const HALF: u32 = 0x3F00_0000;
/// 2。
const TWO: u32 = 0x4000_0000;

/// 座標系の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hand {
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
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Hand, Single) -> Single)]
    fn towards(self, value: Single) -> Single {
        value.negated_if(self == Hand::Right)
    }

    /// 左手系なら符号を変えた値、右手系ならそのまま。
    ///
    /// # 契約
    /// - 後: 左手系なら符号を変えた値、右手系ならそのまま @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Hand, Wide) -> Wide)]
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
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Hand, Single, Single) -> Wide)]
    fn difference(self, a: Single, b: Single) -> Wide {
        match self {
            Hand::Left => a.wide() - b,
            Hand::Right => b.wide() - a,
        }
    }
}

/// 奥行きの範囲 (近い面と遠い面)。
#[derive(Clone, Copy, Debug)]
pub(super) struct Depth {
    /// 近い面。
    pub(super) near: Single,
    /// 遠い面。
    pub(super) far: Single,
}

impl Depth {
    /// 透視の、奥行きの倍率と平行移動。
    ///
    /// # 契約
    /// - 後: 透視の、奥行きの倍率と平行移動 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Depth, Hand) -> (Single, Single))]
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
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Depth, Hand) -> (Single, Single))]
    fn parallel(self, hand: Hand) -> (Single, Single) {
        let Depth { near, far } = self;
        let one = near.like(crate::win::float::ONE).wide();
        let scale = (one / hand.difference(far, near)).single();
        (scale, (hand.behind(scale.wide()) * near).single())
    }
}

/// 近い面の、一つの軸の端から端まで。
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    /// 左か下の端。
    pub(super) low: Single,
    /// 右か上の端。
    pub(super) high: Single,
}

/// 透視の射影の行列 (`x`・`y` は軸の倍率、`skew` は中心のずれ)。
///
/// # 契約
/// - 後: 軸の倍率を対角に、中心のずれを 2 行に、奥行きの倍率と平行移動を 2 行と 3 行に置いた行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, [Single; 2], [Single; 2], Depth) -> Matrix)]
fn perspective_axes(floats: Floats, hand: Hand, [x, y]: [Single; 2], [skew_x, skew_y]: [Single; 2], depth: Depth) -> Matrix {
    let (scale, shift) = depth.perspective(hand);
    let o = floats.zero();
    [[x, o, o, o], [o, y, o, o], [skew_x, skew_y, scale, hand.towards(floats.one())], [o, o, shift, o]]
}

/// 近い面の幅と高さで決める透視の射影。
///
/// # 契約
/// - 後: 幅と高さで決める透視の射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, [Single; 2], Depth) -> Matrix)]
pub(super) fn perspective_sized(floats: Floats, hand: Hand, [width, height]: [Single; 2], depth: Depth) -> Matrix {
    let near = depth.near.wide();
    let twice = near + near;
    let axes = [(twice / width.wide()).single(), (twice / height.wide()).single()];
    perspective_axes(floats, hand, axes, [floats.zero(); 2], depth)
}

/// 縦の視野の角と縦横の比で決める透視の射影。
///
/// # 契約
/// - 後: 縦の視野の角と縦横の比で決める透視の射影の行列 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, Single, Single, Depth) -> Matrix)]
pub(super) fn perspective_fov(floats: Floats, hand: Hand, fov: Single, aspect: Single, depth: Depth) -> Matrix {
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
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, [Span; 2], Depth) -> Matrix)]
pub(super) fn perspective_sides(floats: Floats, hand: Hand, [across, upward]: [Span; 2], depth: Depth) -> Matrix {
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
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, [Single; 2], Depth) -> Matrix)]
pub(super) fn parallel_sized(floats: Floats, hand: Hand, [width, height]: [Single; 2], depth: Depth) -> Matrix {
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
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, [Span; 2], Depth) -> Matrix)]
pub(super) fn parallel_sides(floats: Floats, hand: Hand, [across, upward]: [Span; 2], depth: Depth) -> Matrix {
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
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Single; 3], [Single; 3]) -> [Single; 3])]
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
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, Hand, [Single; 3], [Single; 3], [Single; 3]) -> Matrix)]
pub(super) fn look_at(floats: Floats, hand: Hand, eye: [Single; 3], at: [Single; 3], up: [Single; 3]) -> Matrix {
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

/// D3DVIEWPORT9。
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    /// 左上 (画素)。
    pub(super) origin: [u32; 2],
    /// 幅と高さ (画素)。
    pub(super) size: [u32; 2],
    /// 奥行きの範囲。
    pub(super) depth: Depth,
}

impl Viewport {
    /// ゲストの 6 語の並び (左・上・幅・高さ・近い奥行き・遠い奥行き) のビューポート。
    ///
    /// # 契約
    /// - 後: 左・上・幅・高さは整数、奥行きの範囲は単精度のビューポート @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (載せるだけ)
    #[flux_rs::spec(fn(Floats, [u32; 6]) -> Viewport)]
    pub(super) const fn read(floats: Floats, [left, top, width, height, near, far]: [u32; 6]) -> Viewport {
        Viewport { origin: [left, top], size: [width, height], depth: Depth { near: floats.single(near), far: floats.single(far) } }
    }

    /// 近い奥行きの他の欄と点を x87 の登録に読む (FILD と FLD)。
    ///
    /// # 契約
    /// - 後: 同じ値の登録の値 @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素の数はどの値でも (登録の値に全て収まる)
    #[flux_rs::spec(fn(Viewport, Floats, [Single; 3]) -> Loaded)]
    fn loaded(self, floats: Floats, point: [Single; 3]) -> Loaded {
        let whole = |value: u32| floats.integer(value);
        Loaded {
            origin: self.origin.map(whole),
            size: self.size.map(whole),
            near: self.depth.near,
            far: self.depth.far.wide(),
            one: floats.one().wide(),
            point: point.map(Single::wide),
        }
    }

    /// 射影した座標を画面の座標にする。
    ///
    /// # 契約
    /// - 後: 画面の座標 (画素) と奥行き @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Viewport, Floats, [Single; 3]) -> [Single; 3])]
    fn screen(self, floats: Floats, point: [Single; 3]) -> [Single; 3] {
        let Loaded { origin: [left, top], size: [width, height], near, far, one, point: [x, y, z] } = self.loaded(floats, point);
        let half = floats.single(HALF).wide();
        [
            (((one + x) * width) * half + left).single(),
            (((one - y) * height) * half + top).single(),
            (z * (far - near) + near).single(),
        ]
    }

    /// 画面の座標を射影した座標に戻す。
    ///
    /// # 契約
    /// - 後: 画面の左上と右下を -1 から 1 に戻した座標 @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
    #[flux_rs::spec(fn(Viewport, Floats, [Single; 3]) -> [Single; 3])]
    fn flattened(self, floats: Floats, point: [Single; 3]) -> [Single; 3] {
        let two = floats.single(TWO).wide();
        let Loaded { origin: [left, top], size: [width, height], near, far, one, point: [x, y, z] } = self.loaded(floats, point);
        [
            (((x - left) * two) / width - one).single(),
            (-(((y - top) * two) / height) + one).single(),
            ((z - near) / (far - near)).single(),
        ]
    }
}

/// x87 の登録に読んだビューポートと点。
struct Loaded {
    /// 左上。
    origin: [Wide; 2],
    /// 幅と高さ。
    size: [Wide; 2],
    /// 近い奥行き。登録に読まず、メモリから直に計算に使う (他が NaN なら非正規化数の旗が起きない)。
    near: Single,
    /// 遠い奥行き。
    far: Wide,
    /// 1。
    one: Wide,
    /// 点。
    point: [Wide; 3],
}

/// 行列と、それで一つの点を変換する計算の順。
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    /// 行列。
    pub(super) matrix: Matrix,
    /// ゲストの行列なら番地で決まる順、計算した行列なら [`Route::Aligned`]。
    pub(super) route: Route,
}

/// 与えられた行列を順に掛けた積。一つも無ければ `None`。
///
/// # 契約
/// - 拒む: 一つも無ければ `None`
/// - 後: 在る行列だけを前から順に掛けた積 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn([Option<Placed>; 3]) -> Option<Placed>)]
fn chained(matrices: [Option<Placed>; 3]) -> Option<Placed> {
    matrices.into_iter().flatten().reduce(|Placed { matrix: first, .. }, Placed { matrix: second, .. }| {
        Placed { matrix: multiply(&first, &second), route: Route::Aligned }
    })
}

/// 点を世界・視点・射影の行列 `matrices` で変換し、画面の座標にする。
///
/// # 契約
/// - 後: 画面の座標。ビューポートが無ければ射影した座標 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 3], Option<Viewport>, [Option<Placed>; 3]) -> [Single; 3])]
pub(super) fn project(floats: Floats, point: [Single; 3], viewport: Option<Viewport>, matrices: [Option<Placed>; 3]) -> [Single; 3] {
    let Placed { matrix, route } = chained(matrices).unwrap_or(Placed { matrix: identity(floats), route: Route::Aligned });
    let moved = coord3(point, &matrix, route);
    viewport.map_or(moved, |viewport| viewport.screen(floats, moved))
}

/// 画面の座標を世界の座標へ戻せない (行列が一つだけで逆にできない)。実機は初期化しない記憶の行列で変換する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Irreversible;

/// 画面の座標を世界の座標へ戻す。行列の積が逆にできなければ、積のまま変換する (実機と同じ)。
///
/// # 契約
/// - 拒む: 行列が一つだけで逆にできなければ [`Irreversible`]
/// - 後: 世界の座標。行列が二つ以上で積が逆にできなければ、積のまま変換した座標 @test(sake::guests dxnear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (NaN と無限大も規則どおりに計算する)
#[flux_rs::spec(fn(Floats, [Single; 3], Option<Viewport>, [Option<Placed>; 3]) -> Result<[Single; 3], Irreversible>)]
pub(super) fn unproject(floats: Floats, point: [Single; 3], viewport: Option<Viewport>, matrices: [Option<Placed>; 3]) -> Result<[Single; 3], Irreversible> {
    let several = matrices.iter().flatten().count() > 1;
    let (matrix, raised) = match chained(matrices) {
        None => (identity(floats), Raised::default()),
        Some(Placed { matrix: product, .. }) => {
            let Inverse { matrix: inverse, determinant } = inverse(product);
            match inverse {
                Some(inverse) => (inverse, Raised::default()),
                None if several => (product, Raised::of(&[determinant])),
                None => return Err(Irreversible),
            }
        }
    };
    let point = viewport.map_or(point, |viewport| viewport.flattened(floats, point));
    Ok(coord3(point, &matrix, Route::Aligned).map(|value| value.after(raised)))
}
