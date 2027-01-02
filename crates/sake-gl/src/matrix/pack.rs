//! 互換パック (Mesa) の回転と投影。GDI Generic と違い、単精度で計算する (guest/gl2matrices.golden)。

use super::{Matrix, Planes, narrow};
use crate::error::GlError;

/// 一つの向きだけの軸の回転の、残る二つの向き。
#[derive(Clone, Copy)]
enum Only {
    X,
    Y,
    Z,
}

impl Matrix {
    /// 軸の周りの `degrees` 度の回転 (互換パックの glRotate)。
    ///
    /// # 契約
    /// - 拒む: 一つの向きだけでない軸の長さが 1e-4 以下なら `None` (行列を変えない) @test(short_axes_turn_nothing)
    /// - 後: 単精度のラジアンの正弦と余弦を使い、一つの向きだけの軸は長さに関わらず回し、他は軸を長さで割る @test(pack_steps_match_the_measured_bits) @test(sake::guests gl2matrices::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn turned_by_pack([degrees, x, y, z]: [f32; 4]) -> Option<Matrix> {
        let radians = narrow(f64::from(degrees) * core::f64::consts::PI / 180.0);
        let (s, c) = (libm::sinf(radians), libm::cosf(radians));
        let only = match (x != 0.0, y != 0.0, z != 0.0) {
            (true, false, false) => Some((Only::X, x)),
            (false, true, false) => Some((Only::Y, y)),
            (false, false, true) => Some((Only::Z, z)),
            (false, false, false) | (true, true, _) | (true, false, true) | (false, true, true) => None,
        };
        if let Some((axis, along)) = only {
            return Some(Matrix::about(axis, if along < 0.0 { -s } else { s }, c));
        }
        let length = libm::sqrtf(x * x + y * y + z * z);
        if length <= 1.0e-4 {
            return None;
        }
        let (x, y, z) = (x / length, y / length, z / length);
        let rest = 1.0 - c;
        let (xy, yz, zx) = (x * y * rest, y * z * rest, z * x * rest);
        let (xs, ys, zs) = (x * s, y * s, z * s);
        Some(Matrix([
            [x * x * rest + c, xy + zs, zx - ys, 0.0],
            [xy - zs, y * y * rest + c, yz + xs, 0.0],
            [zx + ys, yz - xs, z * z * rest + c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]))
    }

    /// 平行移動した行列 (互換パックの glTranslate は最後の列だけを変えるので、他の列の 0 の符号は残る)。
    ///
    /// # 契約
    /// - 後: 最後の列が移動量を掛けた点、他の列は同じ @test(pack_translations_keep_the_other_columns)
    #[must_use]
    pub(crate) const fn translated_by_pack(&self, [x, y, z]: [f32; 3]) -> Matrix {
        let Matrix([a, b, c, _]) = *self;
        Matrix([a, b, c, self.apply([x, y, z, 1.0])])
    }

    /// `axis` の周りの回転。
    const fn about(axis: Only, s: f32, c: f32) -> Matrix {
        let Matrix([first, second, third, last]) = Matrix::IDENTITY;
        Matrix(match axis {
            Only::X => [first, [0.0, c, s, 0.0], [0.0, -s, c, 0.0], last],
            Only::Y => [[c, 0.0, -s, 0.0], second, [s, 0.0, c, 0.0], last],
            Only::Z => [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], third, last],
        })
    }

    /// 平行な投影 (互換パックの glOrtho)。
    ///
    /// # 契約
    /// - 拒む: 向かい合う二つの面が同じなら [`GlError::InvalidValue`] @test(pack_projections_match_the_measured_bits)
    /// - 後: 面を単精度に丸めてから、単精度で計算した投影 @test(pack_projections_match_the_measured_bits)
    pub(crate) fn ortho_of_pack(planes: &Planes) -> Result<Matrix, GlError> {
        planes.parallel()?;
        let [left, right, bottom, top, near, far] = planes.narrowed();
        let (width, height, depth) = (right - left, top - bottom, far - near);
        Ok(Matrix([
            [2.0 / width, 0.0, 0.0, 0.0],
            [0.0, 2.0 / height, 0.0, 0.0],
            [0.0, 0.0, -2.0 / depth, 0.0],
            [-(right + left) / width, -(top + bottom) / height, -(far + near) / depth, 1.0],
        ]))
    }

    /// 遠近の投影 (互換パックの glFrustum)。
    ///
    /// # 契約
    /// - 拒む: 向かい合う二つの面が同じか、手前か奥の面が正でなければ [`GlError::InvalidValue`] @test(pack_projections_match_the_measured_bits)
    /// - 後: 面を単精度に丸めてから、単精度で計算した投影 @test(pack_projections_match_the_measured_bits)
    pub(crate) fn frustum_of_pack(planes: &Planes) -> Result<Matrix, GlError> {
        planes.perspective()?;
        let [left, right, bottom, top, near, far] = planes.narrowed();
        let (width, height, depth) = (right - left, top - bottom, far - near);
        Ok(Matrix([
            [2.0 * near / width, 0.0, 0.0, 0.0],
            [0.0, 2.0 * near / height, 0.0, 0.0],
            [(right + left) / width, (top + bottom) / height, -(far + near) / depth, -1.0],
            [0.0, 0.0, -(2.0 * far * near) / depth, 0.0],
        ]))
    }
}

impl Planes {
    /// 左、右、下、上、手前、奥を単精度にした値。
    fn narrowed(&self) -> [f32; 6] {
        let Planes { left, right, bottom, top, near, far } = *self;
        [left, right, bottom, top, near, far].map(narrow)
    }
}
