//! 行列とその積み場。掛け方と丸めは kikizake の opengl の matrix-* (Windows 実機) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::cmp::Ordering;

use crate::error::GlError;
use crate::number::narrow;

/// 列優先の 4x4 の行列 (列ごとの 4 つの値)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [[f32; 4]; 4]);

/// 度をラジアンにする係数。
const RADIANS: f32 = core::f32::consts::PI / 180.0;

impl Matrix {
    /// 単位行列。
    pub const IDENTITY: Matrix = Matrix([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    /// 列 `v` に掛けた列。四つの積を先頭から足す (0 から足し始めないので、0 の符号が残る)。
    ///
    /// # 契約
    /// - 後: 各行の四つの積を先頭から順に単精度で足した和 @test(products_keep_the_sign_of_zero)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 4]) -> [f32; 4])]
    pub const fn apply(&self, v: [f32; 4]) -> [f32; 4] {
        let Matrix([[a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]]) = *self;
        let [x, y, z, w] = v;
        [
            a0 * x + b0 * y + c0 * z + d0 * w,
            a1 * x + b1 * y + c1 * z + d1 * w,
            a2 * x + b2 * y + c2 * z + d2 * w,
            a3 * x + b3 * y + c3 * z + d3 * w,
        ]
    }

    /// 頂点の列 `v` に掛けた列。四つの積を、w・x・y・z の順に足す。
    ///
    /// # 契約
    /// - 後: 各行の四つの積を、最後の列のものから順に単精度で足した和 @test(vertices_start_from_their_w)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 4]) -> [f32; 4])]
    pub const fn project(&self, v: [f32; 4]) -> [f32; 4] {
        let Matrix([a, b, c, d]) = *self;
        let [x, y, z, w] = v;
        Matrix([d, a, b, c]).apply([w, x, y, z])
    }

    /// 右から `right` を掛けた行列。
    ///
    /// # 契約
    /// - 後: `right` の各列に [`Matrix::apply`] を掛けたもの @test(products_keep_the_sign_of_zero)
    #[must_use]
    pub fn times(&self, right: &Matrix) -> Matrix {
        Matrix(right.0.map(|column| self.apply(column)))
    }

    /// 行と列を入れ替えた行列。
    ///
    /// # 契約
    /// - 後: 行と列を入れ替えた値 @test(transposing_twice_changes_nothing)
    #[must_use]
    pub const fn transposed(&self) -> Matrix {
        let Matrix([[a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]]) = *self;
        Matrix([[a0, b0, c0, d0], [a1, b1, c1, d1], [a2, b2, c2, d2], [a3, b3, c3, d3]])
    }

    /// x と y だけを混ぜる (z と w に関わらない) 行列か。x と y が混ざらない行列は違う。
    ///
    /// # 契約
    /// - 後: x から y か y から x の値が 0 でなく、z と w に関わる値が全て 0 で、右下が 1 @test(only_xy_mixing_is_named)
    #[must_use]
    pub fn mixes_only_xy(&self) -> bool {
        let Matrix([[_, yx, zx, wx], [xy, _, zy, wy], [xz, yz, _, wz], [_, _, _, ww]]) = *self;
        (xy != 0.0 || yx != 0.0) && [zx, wx, zy, wy, xz, yz, wz] == [0.0; 7] && ww == 1.0
    }

    /// 逆行列の転置 (面の式と法線を目の座標にする行列)。単精度で、どの列も (0, 0, 0, 1) の行で終わる行列は左上の 3x3 の
    /// 余因子から、他は 4x4 の余因子から作る。
    ///
    /// # 契約
    /// - 拒む: 行列式が 0 なら `None` @test(inverses_undo_the_matrix)
    /// - 後: 逆行列の転置 (足す順は guest/glcalc.golden の inverse から決めた) @test(inverses_undo_the_matrix) @test(sake::guests glcalc::the_default_host_matches_windows)
    #[must_use]
    pub fn inverse_transposed(&self) -> Option<Matrix> {
        let Matrix([p, q, r, s]) = *self;
        let ([p0, p1, p2, pw], [q0, q1, q2, qw], [r0, r1, r2, rw], [s0, s1, s2, sw]) = (p, q, r, s);
        if [pw, qw, rw, sw] == [0.0, 0.0, 0.0, 1.0] {
            let (p, q, r) = ([p0, p1, p2], [q0, q1, q2], [r0, r1, r2]);
            let (first, second, third) = (cross(q, r), cross(r, p), cross(p, q));
            let ([x, _, _], [y, _, _], [z, _, _]) = (first, second, third);
            let scale = reciprocal(q0 * y + r0 * z + p0 * x)?;
            let column = |part: [f32; 3]| {
                let [x, y, z] = part.map(|part| part * scale);
                [x, y, z, -(x * s0 + y * s1 + z * s2)]
            };
            return Some(Matrix([column(first), column(second), column(third), [0.0, 0.0, 0.0, 1.0]]));
        }
        let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (minors(q, r, s), minors(p, r, s));
        let ([c0, c1, c2, c3], [d0, d1, d2, d3]) = (minors(p, q, s), minors(p, q, r));
        let first = [even(a0), odd(a1), even(a2), odd(a3)];
        let second = [odd(b0), even(b1), odd(b2), even(b3)];
        let third = [even(c0), odd(c1), even(c2), odd(c3)];
        let fourth = [odd(d0), even(d1), odd(d2), even(d3)];
        let ([x, ..], [y, ..], [z, ..], [w, ..]) = (first, second, third, fourth);
        let scale = reciprocal(r0 * z + s0 * w + q0 * y + p0 * x)?;
        Some(Matrix([first, second, third, fourth].map(|column| column.map(|part| part * scale))))
    }

    /// 平行移動 (glTranslate)。
    ///
    /// # 契約
    /// - 後: 最後の列が `(x, y, z, 1)` の、他は単位行列 @test(steps_match_the_measured_bits)
    #[must_use]
    pub const fn translation(x: f32, y: f32, z: f32) -> Matrix {
        let Matrix([a, b, c, _]) = Matrix::IDENTITY;
        Matrix([a, b, c, [x, y, z, 1.0]])
    }

    /// 始めの三つの列を `x`・`y`・`z` 倍した行列 (glScale はその場で掛けるので、負の倍率で 0 が負になる)。
    ///
    /// # 契約
    /// - 後: 始めの三つの列の値を倍率に掛けたもの。最後の列は同じ @test(steps_match_the_measured_bits)
    #[must_use]
    pub fn scaled(&self, x: f32, y: f32, z: f32) -> Matrix {
        let Matrix([a, b, c, d]) = *self;
        Matrix([a.map(|v| v * x), b.map(|v| v * y), c.map(|v| v * z), d])
    }

    /// 軸の周りの `degrees` 度の回転 (glRotate)。軸の長さが 0 なら軸を縮めない。
    ///
    /// # 契約
    /// - 後: 軸を長さの逆数で縮め、単精度のラジアンの正弦と余弦を倍精度で求めて丸め、残りを単精度で計算した行列。
    ///   長さが 0 の軸は縮めない (対角の始めの三つが余弦になる) @test(steps_match_the_measured_bits) @test(sake::guests glcalc::the_default_host_matches_windows)
    #[must_use]
    pub fn rotation(degrees: f32, x: f32, y: f32, z: f32) -> Matrix {
        let length = (x * x + y * y + z * z).sqrt();
        let shrink = if length == 0.0 { 1.0 } else { 1.0 / length };
        let (x, y, z) = (x * shrink, y * shrink, z * shrink);
        let (sine, cosine) = libm::sincos(f64::from(degrees * RADIANS));
        Matrix::turned([x, y, z], narrow(sine), narrow(cosine))
    }

    /// 長さ 1 の軸の周りの、サイン `s` とコサイン `c` の回転。
    ///
    /// # 契約
    /// - 後: 軸を保つ回転の行列。軸の長さが 0 なら対角が `c` の行列 @kani(gl_matrix_rotation) @test(sake::guests glcalc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの数でも (計算するだけ)
    #[flux_rs::spec(fn([f32; 3], f32, f32) -> Matrix)]
    const fn turned([x, y, z]: [f32; 3], s: f32, c: f32) -> Matrix {
        let rest = 1.0 - c;
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, yz, zx) = (x * y, y * z, z * x);
        Matrix([
            [xx + (1.0 - xx) * c, xy * rest + z * s, zx * rest - y * s, 0.0],
            [xy * rest - z * s, yy + (1.0 - yy) * c, yz * rest + x * s, 0.0],
            [zx * rest + y * s, yz * rest - x * s, zz + (1.0 - zz) * c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// 平行な投影 (glOrtho)。
    ///
    /// # 契約
    /// - 拒む: 向かい合う二つの面が同じなら [`GlError::InvalidValue`]
    /// - 後: 倍精度で計算して一度だけ単精度に丸めた投影 @test(projections_are_rounded_once)
    pub fn ortho(planes: &Planes) -> Result<Matrix, GlError> {
        let Planes { left, right, bottom, top, near, far } = *planes;
        planes.parallel()?;
        Ok(Matrix([
            [narrow(2.0 / (right - left)), 0.0, 0.0, 0.0],
            [0.0, narrow(2.0 / (top - bottom)), 0.0, 0.0],
            [0.0, 0.0, narrow(-2.0 / (far - near)), 0.0],
            [narrow(-(right + left) / (right - left)), narrow(-(top + bottom) / (top - bottom)), narrow(-(far + near) / (far - near)), 1.0],
        ]))
    }

    /// 遠近の投影 (glFrustum)。
    ///
    /// # 契約
    /// - 拒む: 向かい合う二つの面が同じか、手前か奥の面が正でなければ [`GlError::InvalidValue`]
    /// - 後: 面の間を単精度に丸め、残りを倍精度で計算して単精度に丸めた投影 @test(projections_are_rounded_once) @test(sake::guests glcalc::the_default_host_matches_windows)
    pub fn frustum(planes: &Planes) -> Result<Matrix, GlError> {
        let Planes { left, right, bottom, top, near, far } = *planes;
        planes.perspective()?;
        let [width, height, depth] = [right - left, top - bottom, far - near].map(|size| f64::from(narrow(size)));
        Ok(Matrix([
            [narrow(2.0 * near / width), 0.0, 0.0, 0.0],
            [0.0, narrow(2.0 * near / height), 0.0, 0.0],
            [narrow((right + left) / width), narrow((top + bottom) / height), narrow(-(far + near) / depth), -1.0],
            [0.0, 0.0, narrow(-2.0 * far * near / depth), 0.0],
        ]))
    }
}

/// 投影の六つの面 (glOrtho と glFrustum の引数)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planes {
    /// 左。
    pub left: f64,
    /// 右。
    pub right: f64,
    /// 下。
    pub bottom: f64,
    /// 上。
    pub top: f64,
    /// 手前。
    pub near: f64,
    /// 奥。
    pub far: f64,
}

impl Planes {
    /// glOrtho に渡せる箱か。
    ///
    /// # 契約
    /// - 拒む: 向かい合う面が同じなら [`GlError::InvalidValue`] @kani(gl_matrix_projections)
    /// - 後: 三つの向きのどれにも厚みがある @kani(gl_matrix_projections)
    pub fn parallel(&self) -> Result<(), GlError> {
        if self.flat() { Err(GlError::InvalidValue) } else { Ok(()) }
    }

    /// glFrustum に渡せる箱か。
    ///
    /// # 契約
    /// - 拒む: [`Planes::parallel`] の拒むものと、0 以下の距離は [`GlError::InvalidValue`] @kani(gl_matrix_projections)
    /// - 後: 三つの向きのどれにも厚みがあり、二つの距離が 0 以下でない @kani(gl_matrix_projections)
    pub fn perspective(&self) -> Result<(), GlError> {
        self.parallel()?;
        if self.near <= 0.0 || self.far <= 0.0 { Err(GlError::InvalidValue) } else { Ok(()) }
    }

    /// 向かい合う二つの面が同じか。
    ///
    /// # 契約
    /// - 後: 左右・上下・手前と奥のどれかが等しい @test(projections_are_rounded_once)
    fn flat(&self) -> bool {
        [self.left, self.bottom, self.near].into_iter().zip([self.right, self.top, self.far]).any(|(low, high)| low.partial_cmp(&high).is_some_and(Ordering::is_eq))
    }
}

/// 0 でない数の逆数。
///
/// # 契約
/// - 拒む: 0 なら `None` @test(inverses_undo_the_matrix)
/// - 後: 逆数 @test(inverses_undo_the_matrix)
fn reciprocal(value: f32) -> Option<f32> {
    (value != 0.0).then(|| value.recip())
}

/// 三つの値の外積。
///
/// # 契約
/// - 後: `x` と `y` の外積 @test(inverses_undo_the_matrix)
///
/// 篩型で絞らない: どの値でも (受け取って計算するだけ)
#[flux_rs::spec(fn([f32; 3], [f32; 3]) -> [f32; 3])]
const fn cross([x0, x1, x2]: [f32; 3], [y0, y1, y2]: [f32; 3]) -> [f32; 3] {
    [x1 * y2 - x2 * y1, x2 * y0 - x0 * y2, x0 * y1 - x1 * y0]
}

/// 三つの列の、行を一つずつ除いた小行列式の、足す前の三つの項。始めの二つの行を除くときは残った方の行、終わりの二つの行を
/// 除くときも残った方の行で展開する。
///
/// # 契約
/// - 後: 除く行の順の、項の組 @test(inverses_undo_the_matrix)
///
/// 篩型で絞らない: どの値でも (受け取って計算するだけ)
#[flux_rs::spec(fn([f32; 4], [f32; 4], [f32; 4]) -> [[f32; 3]; 4])]
const fn minors([x0, x1, x2, x3]: [f32; 4], [y0, y1, y2, y3]: [f32; 4], [z0, z1, z2, z3]: [f32; 4]) -> [[f32; 3]; 4] {
    let [ax, ay, az] = [y2 * z3 - y3 * z2, z2 * x3 - z3 * x2, x2 * y3 - x3 * y2];
    let [bx, by, bz] = [y0 * z1 - y1 * z0, z0 * x1 - z1 * x0, x0 * y1 - x1 * y0];
    [[x1 * ax, y1 * ay, z1 * az], [x0 * ax, y0 * ay, z0 * az], [x3 * bx, y3 * by, z3 * bz], [x2 * bx, y2 * by, z2 * bz]]
}

/// 符号の正の余因子。
///
/// # 契約
/// - 後: 項を始めから足した和 @test(inverses_undo_the_matrix)
///
/// 篩型で絞らない: どの値でも (受け取って計算するだけ)
#[flux_rs::spec(fn([f32; 3]) -> f32)]
const fn even([x, y, z]: [f32; 3]) -> f32 {
    x + y + z
}

/// 符号の負の余因子。
///
/// # 契約
/// - 後: 二つ目の項から足し、始めの項を最後に足した和の符号を変えた値 @test(inverses_undo_the_matrix)
///
/// 篩型で絞らない: どの値でも (受け取って計算するだけ)
#[flux_rs::spec(fn([f32; 3]) -> f32)]
const fn odd([x, y, z]: [f32; 3]) -> f32 {
    -(y + z + x)
}
