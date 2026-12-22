//! 行列とその積み場。掛け方と丸めは kikizake の opengl の matrix-* (Windows 実機) で測った。

#[cfg(test)]
mod tests;

use crate::error::GlError;

/// 列優先の 4x4 の行列 (列ごとの 4 つの値)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [[f32; 4]; 4]);

/// 度をラジアンにする係数。
const RADIANS: f32 = core::f32::consts::PI / 180.0;

/// 倍精度の値を最も近い単精度の値にする。
///
/// # 契約
/// - 後: 最も近い f32 (範囲の外は無限大) @test(projections_are_rounded_once)
#[must_use]
#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "f64 から f32 への最近接の丸めは as だけが持つ")]
pub const fn narrow(value: f64) -> f32 {
    value as f32
}

impl Matrix {
    /// 単位行列。
    pub const IDENTITY: Matrix = Matrix([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    /// 列 `v` に掛けた列。四つの積を先頭から足す (0 から足し始めないので、0 の符号が残る)。
    ///
    /// # 契約
    /// - 後: 各行の四つの積を先頭から順に単精度で足した和 @test(products_keep_the_sign_of_zero)
    #[must_use]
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

    /// 法線 `n` を、左上の 3x3 の逆を右から掛けて目の座標にする。
    ///
    /// # 契約
    /// - 拒む: 左上の 3x3 の行列式が 0 なら `None` @test(normals_turn_with_the_inverse)
    /// - 後: 倍精度で計算して一度だけ単精度に丸めた `n M^-1` @test(normals_turn_with_the_inverse)
    ///
    /// 篩型で絞らない: ゲストの渡すどの法線でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 3]) -> Option<[f32; 3]>)]
    pub fn normal(&self, n: [f32; 3]) -> Option<[f32; 3]> {
        let Matrix([[a, b, c, _], [d, e, f, _], [g, h, i, _], _]) = *self;
        let [a, b, c, d, e, f, g, h, i] = [a, b, c, d, e, f, g, h, i].map(f64::from);
        let [x, y, z] = n.map(f64::from);
        let determinant = a * (e * i - h * f) - d * (b * i - h * c) + g * (b * f - e * c);
        if determinant == 0.0 {
            return None;
        }
        Some([
            narrow(x * ((e * i - h * f) / determinant) + y * ((h * c - b * i) / determinant) + z * ((b * f - e * c) / determinant)),
            narrow(x * ((g * f - d * i) / determinant) + y * ((a * i - g * c) / determinant) + z * ((d * c - a * f) / determinant)),
            narrow(x * ((d * h - g * e) / determinant) + y * ((g * b - a * h) / determinant) + z * ((a * e - d * b) / determinant)),
        ])
    }

    /// 逆行列。単精度で、下の行が 0 0 0 1 の行列は左上の 3x3 の余因子から、他は 4x4 の余因子から作る。
    ///
    /// # 契約
    /// - 拒む: 行列式が 0 なら `None` @test(inverses_undo_the_matrix)
    /// - 後: 逆行列 (kikizake の tex-eye-more-* と guest/glset.golden の plane の丸め) @test(inverses_undo_the_matrix) @test(sake::guests glset::the_default_host_matches_windows)
    #[must_use]
    pub fn inverse(&self) -> Option<Matrix> {
        let Matrix([[a, e, i, m], [b, f, j, n], [c, g, k, o], [d, h, l, p]]) = *self;
        // 余因子の一つ。`x`・`y`・`z` は残った行。
        let minor = |x: [f32; 3], y: [f32; 3], z: [f32; 3]| {
            let ([xa, xb, xc], [ya, yb, yc], [za, zb, zc]) = (x, y, z);
            xa * (yb * zc - yc * zb) - xb * (ya * zc - yc * za) + xc * (ya * zb - yb * za)
        };
        if m == 0.0 && n == 0.0 && o == 0.0 && p == 1.0 {
            let first = [f * k - g * j, -(e * k - g * i), e * j - f * i];
            let second = [-(b * k - c * j), a * k - c * i, -(a * j - b * i)];
            let third = [b * g - c * f, -(a * g - c * e), a * f - b * e];
            let [x, y, z] = first;
            let determinant = a * x + b * y + c * z;
            if determinant == 0.0 {
                return None;
            }
            let scale = determinant.recip();
            let row = |x: f32, y: f32, z: f32| {
                let (x, y, z) = (x * scale, y * scale, z * scale);
                [x, y, z, -(x * d + y * h + z * l)]
            };
            let ([xa, xb, xc], [ya, yb, yc], [za, zb, zc]) = (first, second, third);
            return Some(Matrix([row(xa, ya, za), row(xb, yb, zb), row(xc, yc, zc), [0.0, 0.0, 0.0, 1.0]]).transposed());
        }
        let first = [minor([f, g, h], [j, k, l], [n, o, p]), -minor([e, g, h], [i, k, l], [m, o, p]), minor([e, f, h], [i, j, l], [m, n, p]), -minor([e, f, g], [i, j, k], [m, n, o])];
        let second = [-minor([b, c, d], [j, k, l], [n, o, p]), minor([a, c, d], [i, k, l], [m, o, p]), -minor([a, b, d], [i, j, l], [m, n, p]), minor([a, b, c], [i, j, k], [m, n, o])];
        let third = [minor([b, c, d], [f, g, h], [n, o, p]), -minor([a, c, d], [e, g, h], [m, o, p]), minor([a, b, d], [e, f, h], [m, n, p]), -minor([a, b, c], [e, f, g], [m, n, o])];
        let fourth = [-minor([b, c, d], [f, g, h], [j, k, l]), minor([a, c, d], [e, g, h], [i, k, l]), -minor([a, b, d], [e, f, h], [i, j, l]), minor([a, b, c], [e, f, g], [i, j, k])];
        let [x, y, z, w] = first;
        let determinant = a * x + b * y + c * z + d * w;
        if determinant == 0.0 {
            return None;
        }
        let scale = determinant.recip();
        Some(Matrix([first, second, third, fourth].map(|row| row.map(|part| part * scale))))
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
        let (s, c) = (narrow(sine), narrow(cosine));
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
        if planes.flat() {
            return Err(GlError::InvalidValue);
        }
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
        if planes.flat() || near <= 0.0 || far <= 0.0 {
            return Err(GlError::InvalidValue);
        }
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
    /// 向かい合う二つの面が同じか。
    ///
    /// # 契約
    /// - 後: 左右・上下・手前と奥のどれかが等しい @test(projections_are_rounded_once)
    #[expect(clippy::float_cmp, reason = "Windows は等しい面だけを拒む")]
    const fn flat(&self) -> bool {
        self.left == self.right || self.bottom == self.top || self.near == self.far
    }
}

/// 深さ `DEPTH` までの行列の積み場。今の行列がいつも一つある。
#[derive(Clone, Debug, PartialEq)]
pub struct Stack<const DEPTH: usize> {
    /// 今の行列の下に積んだもの。
    below: Vec<Matrix>,
    /// 今の行列。
    pub top: Matrix,
}

impl<const DEPTH: usize> Default for Stack<DEPTH> {
    fn default() -> Self {
        Stack { below: Vec::new(), top: Matrix::IDENTITY }
    }
}

impl<const DEPTH: usize> Stack<DEPTH> {
    /// 積んだ深さ (今の行列だけなら 1)。
    ///
    /// # 契約
    /// - 後: 1 から `DEPTH` @test(stacks_hold_their_depth)
    ///
    /// 篩型で絞らない: 深さの上限は [`Stack::push`] が守る
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub const fn depth(&self) -> usize {
        self.below.len().saturating_add(1)
    }

    /// 今の行列を写して積む (glPushMatrix)。
    ///
    /// # 契約
    /// - 拒む: 深さが `DEPTH` なら [`GlError::StackOverflow`] で何も変えない
    /// - 後: 深さが一つ増え、今の行列は同じ @test(stacks_hold_their_depth)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(stacks_hold_their_depth)
    pub fn push(&mut self) -> Result<(), GlError> {
        if self.depth() >= DEPTH {
            return Err(GlError::StackOverflow);
        }
        self.below.push(self.top);
        Ok(())
    }

    /// 今の行列を捨てて、下の行列に戻す (glPopMatrix)。
    ///
    /// # 契約
    /// - 拒む: 深さが 1 なら [`GlError::StackUnderflow`] で何も変えない
    /// - 後: 深さが一つ減り、積んだときの行列が今の行列 @test(stacks_hold_their_depth)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(stacks_hold_their_depth)
    pub fn pop(&mut self) -> Result<(), GlError> {
        self.top = self.below.pop().ok_or(GlError::StackUnderflow)?;
        Ok(())
    }
}
