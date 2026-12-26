//! glu32 の計算: 投影の行列、座標の変換、誤りと実装の文字列。
//!
//! 行列は GL の並び (列ごと) の 16 個の数。行列を掛けるのは opengl32 なので、ここは値を作るだけ。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::component::Component;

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
    ///
    /// 篩型で絞らない: どの値でも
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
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
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn([f32; 3]) -> [f32; 3])]
fn unit([x, y, z]: [f32; 3]) -> [f32; 3] {
    let length = libm::sqrt(f64::from(x * x + y * y + z * z)).number();
    if length == 0.0 { [x, y, z] } else { [x / length, y / length, z / length] }
}

/// 外積。
///
/// # 契約
/// - 後: `a` と `b` の外積 @test(sake::guests glumatrix::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Region) -> bool)]
    pub fn has_area(self) -> bool {
        !(self.width <= 0.0 || self.height <= 0.0)
    }

    /// 範囲を窓いっぱいに広げる、移動と倍率。
    ///
    /// # 契約
    /// - 後: 移動してから伸ばすと範囲の中心が原点になる単精度の値 @test(sake::guests glumatrix::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Region, Port) -> ([f32; 3], [f32; 3]))]
    pub fn steps(self, port: Port) -> ([f32; 3], [f32; 3]) {
        let shift = |size: i32, at: f64, from: i32, wide: f64| ((f64::from(size) - 2.0 * (at - f64::from(from))) / wide).number();
        let grow = |size: i32, wide: f64| (f64::from(size) / wide).number();
        let move_by = [shift(port.width, self.x, port.x, self.width), shift(port.height, self.y, port.y, self.height), 0.0];
        (move_by, [grow(port.width, self.width), grow(port.height, self.height), 1.0])
    }
}

/// gluProject と gluUnProject の行列と窓。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// モデルビューの行列。
    pub model: Columns,
    /// 投影の行列。
    pub projection: Columns,
    /// 窓。
    pub port: Port,
}

/// 行列 `matrix` を列ベクトル `vector` に掛ける。
///
/// # 契約
/// - 後: 列の一次結合 @test(projected_points_come_back)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(&Columns, [f64; 4]) -> [f64; 4])]
fn apply(matrix: &Columns, [x, y, z, w]: [f64; 4]) -> [f64; 4] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = *matrix;
    [x * a + y * e + z * i + w * m, x * b + y * f + z * j + w * n, x * c + y * g + z * k + w * o, x * d + y * h + z * l + w * p]
}

/// 掃き出し法の逆行列 (部分の軸の入れ替えつき)。
///
/// # 契約
/// - 拒む: 軸が 0 になれば `None` @test(a_singular_matrix_has_no_inverse)
/// - 後: 逆行列 @test(projected_points_come_back)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(&Columns) -> Option<Columns>)]
fn inverse(matrix: &Columns) -> Option<Columns> {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = *matrix;
    let mut work = [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]];
    let mut made = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    for column in 0..4_usize {
        let mut pivot = column;
        for row in column.saturating_add(1)..4 {
            if entry(&work, row, column).abs() > entry(&work, pivot, column).abs() {
                pivot = row;
            }
        }
        work.swap(column, pivot);
        made.swap(column, pivot);
        let size = entry(&work, column, column);
        if size == 0.0 {
            return None;
        }
        for row in [&mut work, &mut made] {
            if let Some(row) = row.get_mut(column) {
                *row = row.map(|value| value / size);
            }
        }
        let (Some(&base), Some(&carried)) = (work.get(column), made.get(column)) else { return None };
        for row in 0..4 {
            if row != column {
                let factor = entry(&work, row, column);
                if let (Some(from), Some(into)) = (work.get_mut(row), made.get_mut(row)) {
                    *from = core::array::from_fn(|at| value(from, at) - value(&base, at) * factor);
                    *into = core::array::from_fn(|at| value(into, at) - value(&carried, at) * factor);
                }
            }
        }
    }
    let mut flat = [0.0; 16];
    for (out, value) in flat.iter_mut().zip(made.iter().flatten()) {
        *out = *value;
    }
    Some(flat)
}

/// 行の `at` 番目。
///
/// # 契約
/// - 後: その値、範囲の外なら 0 @test(projected_points_come_back)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(&[f64; 4], usize) -> f64)]
fn value(row: &[f64; 4], at: usize) -> f64 {
    row.get(at).copied().absent(Absent::PastEnd, 0.0)
}

/// 表の `row` 行 `column` 列。
///
/// # 契約
/// - 後: その値、範囲の外なら 0 @test(projected_points_come_back)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(&[[f64; 4]; 4], usize, usize) -> f64)]
fn entry(table: &[[f64; 4]; 4], row: usize, column: usize) -> f64 {
    value(table.get(row).absent(Absent::PastEnd, &[0.0; 4]), column)
}

/// 数でない答えは、x86 の既定の NaN (どの目標でも同じビット) にする。
///
/// # 契約
/// - 後: NaN でなければ同じ値 @test(a_missing_number_has_one_shape)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(f64) -> f64)]
const fn settled(value: f64) -> f64 {
    if value.is_nan() { f64::from_bits(0xfff8_0000_0000_0000) } else { value }
}

impl View {
    /// 物の座標の点を窓の座標にする (gluProject)。
    ///
    /// # 契約
    /// - 拒む: 同次の座標が 0 なら `None` @test(a_point_on_the_eye_is_not_projected)
    /// - 後: 窓の座標と深さ @test(projected_points_come_back)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f64; 3]) -> Option<[f64; 3]>)]
    pub fn project(&self, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
        let [x, y, z, w] = apply(&self.projection, apply(&self.model, [x, y, z, 1.0]));
        if w == 0.0 {
            return None;
        }
        let [x, y, z] = [x / w, y / w, z / w].map(|part| part * 0.5 + 0.5);
        let Port { x: left, y: bottom, width, height } = self.port;
        Some([x * f64::from(width) + f64::from(left), y * f64::from(height) + f64::from(bottom), z].map(settled))
    }

    /// 窓の座標の点を物の座標にする (gluUnProject)。
    ///
    /// # 契約
    /// - 拒む: 行列の積に逆が無いか、同次の座標が 0 なら `None` @test(a_singular_matrix_has_no_inverse)
    /// - 後: 物の座標 @test(projected_points_come_back)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f64; 3]) -> Option<[f64; 3]>)]
    pub fn unproject(&self, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = self.model;
        let mut combined = [0.0; 16];
        for (column, part) in combined.as_chunks_mut::<4>().0.iter_mut().zip([[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]]) {
            *column = apply(&self.projection, part);
        }
        let back = inverse(&combined)?;
        let Port { x: left, y: bottom, width, height } = self.port;
        let across = (x - f64::from(left)) / f64::from(width);
        let up = (y - f64::from(bottom)) / f64::from(height);
        let [x, y, z, w] = apply(&back, [across * 2.0 - 1.0, up * 2.0 - 1.0, z * 2.0 - 1.0, 1.0]);
        if w == 0.0 {
            return None;
        }
        Some([x / w, y / w, z / w].map(settled))
    }
}

/// gluErrorString の誤りの番号と文。
const ERRORS: [(u32, &str); 55] = [
    (0, "no error"),
    (0x500, "invalid enumerant"),
    (0x501, "invalid value"),
    (0x502, "invalid operation"),
    (0x503, "stack overflow"),
    (0x504, "stack underflow"),
    (0x505, "out of memory"),
    (100_151, "missing gluTessBeginPolygon"),
    (100_152, "missing gluTessBeginContour"),
    (100_153, "missing gluTessEndPolygon"),
    (100_154, "missing gluTessEndContour"),
    (100_155, "tesselation coordinate too large"),
    (100_156, "need combine callback"),
    (100_157, ""),
    (100_158, ""),
    (100_251, "spline order un-supported"),
    (100_252, "too few knots"),
    (100_253, "valid knot range is empty"),
    (100_254, "decreasing knot sequence knot"),
    (100_255, "knot multiplicity greater than order of spline"),
    (100_256, "endcurve() must follow bgncurve()"),
    (100_257, "bgncurve() must precede endcurve()"),
    (100_258, "missing or extra geometric data"),
    (100_259, "can't draw pwlcurves"),
    (100_260, "missing or extra domain data"),
    (100_261, "missing or extra domain data"),
    (100_262, "endtrim() must precede endsurface()"),
    (100_263, "bgnsurface() must precede endsurface()"),
    (100_264, "curve of improper type passed as trim curve"),
    (100_265, "bgnsurface() must precede bgntrim()"),
    (100_266, "endtrim() must follow bgntrim()"),
    (100_267, "bgntrim() must precede endtrim()"),
    (100_268, "invalid or missing trim curve"),
    (100_269, "bgntrim() must precede pwlcurve()"),
    (100_270, "pwlcurve referenced twice"),
    (100_271, "pwlcurve and nurbscurve mixed"),
    (100_272, "improper usage of trim data type"),
    (100_273, "nurbscurve referenced twice"),
    (100_274, "nurbscurve and pwlcurve mixed"),
    (100_275, "nurbssurface referenced twice"),
    (100_276, "invalid property"),
    (100_277, "endsurface() must follow bgnsurface()"),
    (100_278, "intersecting or misoriented trim curves"),
    (100_279, "intersecting trim curves"),
    (100_280, "UNUSED"),
    (100_281, "unconnected trim curves"),
    (100_282, "unknown knot error"),
    (100_283, "negative vertex count encountered"),
    (100_284, "negative byte-stride encounteed"),
    (100_285, "unknown type descriptor"),
    (100_286, "null control point reference"),
    (100_287, "duplicate point on pwlcurve"),
    (100_900, "invalid enumerant"),
    (100_901, "invalid value"),
    (100_902, "out of memory"),
];

/// ゲストに番地で返す glu32 の文字列の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum GluString {
    /// gluErrorString の文。
    #[save(1)]
    Error(#[save(1)] u32),
    /// gluErrorUnicodeStringEXT の文。
    #[save(2)]
    Wide(#[save(1)] u32),
    /// gluGetString の文。
    #[save(3)]
    Name(#[save(1)] u32),
}

/// GLU_VERSION。
const VERSION: u32 = 100_800;
/// GLU_EXTENSIONS。
const EXTENSIONS: u32 = 100_801;

impl GluString {
    /// 全ての文字列の名前。
    ///
    /// # 契約
    /// - 後: 答えのある名前の全て @test(every_listed_string_has_bytes)
    #[flux_rs::spec(fn() -> _)]
    pub fn all() -> impl Iterator<Item = GluString> {
        ERRORS.iter().flat_map(|(code, _)| [GluString::Error(*code), GluString::Wide(*code)]).chain([GluString::Name(VERSION), GluString::Name(EXTENSIONS)])
    }

    /// 文字列のバイト (終わりの 0 を含む)。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` (Windows は NULL を返す)
    /// - 後: 文のバイト。GL_TESS_ERROR7 と 8 の広い文字の答えは、Windows と同じく 1 と 2 の狭い文字の文 @test(sake::guests glumatrix::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[must_use]
    #[flux_rs::spec(fn(GluString) -> Option<Vec<u8>>)]
    pub fn bytes(self) -> Option<Vec<u8>> {
        let narrow = |text: &str| [text.as_bytes(), &[0]].concat();
        let message = |code: u32| ERRORS.iter().find(|(known, _)| *known == code).map(|(_, text)| *text);
        match self {
            GluString::Error(code) => message(code).map(narrow),
            GluString::Wide(code @ (100_157 | 100_158)) => message(code.checked_sub(6)?).map(|text| [text.as_bytes(), &[0, 0, 0]].concat()),
            GluString::Wide(code) => message(code).map(|text| text.bytes().chain([0]).flat_map(|byte| u16::from(byte).to_le_bytes()).collect()),
            GluString::Name(VERSION) => Some(narrow("1.2.2.0 Microsoft Corporation")),
            GluString::Name(EXTENSIONS) => Some(narrow("GL_EXT_bgra")),
            GluString::Name(_) => None,
        }
    }
}
