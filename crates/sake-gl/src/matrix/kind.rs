//! 互換パック (Mesa) が行列ごとに覚える、掛けた操作の種類と、そこから決まる `gl_NormalMatrix` の作り方。
//! 単位行列にしても操作の種類は消えず、読み込みと掛け算の後は中身から数え直す (guest/gl2inverse.golden)。

use sake_save::Save;

use super::Matrix;

/// 掛けた操作の種類の集まり。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Made(u8);

impl Made {
    /// 種類が無い。
    pub(crate) const NONE: Made = Made(0);
    /// 任意の行列の掛け算か読み込み、または射影でも回転でも書けない形。
    pub(crate) const GENERAL: Made = Made(1);
    /// 回転。
    pub(crate) const ROTATION: Made = Made(2);
    /// 平行移動。
    pub(crate) const TRANSLATION: Made = Made(4);
    /// 三つの向きが同じ拡大。
    pub(crate) const UNIFORM_SCALE: Made = Made(8);
    /// 向きごとに違う拡大。
    pub(crate) const GENERAL_SCALE: Made = Made(16);
    /// ゆがみ。
    pub(crate) const GENERAL_3D: Made = Made(32);
    /// 遠近の投影。
    pub(crate) const PERSPECTIVE: Made = Made(64);

    /// 逆行列を作れなかった。
    pub(crate) const SINGULAR: Made = Made(128);

    /// `other` の種類も持つ集まり。
    ///
    /// # 契約
    /// - 後: 両方の種類 @test(made_kinds_accumulate)
    #[must_use]
    pub(crate) const fn with(self, other: Made) -> Made {
        Made(self.0 | other.0)
    }

    /// `other` の種類を除いた集まり。
    ///
    /// # 契約
    /// - 後: `other` に無い種類だけ @test(made_kinds_accumulate)
    #[must_use]
    pub(crate) const fn without(self, other: Made) -> Made {
        Made(self.0 & !other.0)
    }

    /// `other` のどれかを持つか。
    const fn any(self, other: Made) -> bool {
        self.0 & other.0 != 0
    }

    /// `allowed` の外の種類が無いか。
    const fn within(self, allowed: Made) -> bool {
        self.0 & !allowed.0 == 0
    }
}

/// 逆行列の作り方を決める行列の形。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Shape {
    /// 単位行列。
    #[default]
    Identity,
    /// 拡大と平行移動だけ。
    Unturned,
    /// 下の行が (0, 0, 0, 1) のそのほかの行列。
    Affine,
    /// 射影とそのほか。
    General,
}

/// 二乗して 1e-6 の二乗より小さいか。
fn near(difference: f32) -> bool {
    difference * difference < 1.0e-6 * 1.0e-6
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    let ([a0, a1, a2], [b0, b1, b2]) = (a, b);
    a0 * b0 + a1 * b1 + a2 * b2
}

impl Matrix {
    /// 読み込みと掛け算の後に、中身から形と操作の種類を数える。
    ///
    /// # 契約
    /// - 後: 中身の 0 と 1 の並びから選ぶ形と種類 @test(analysis_reads_the_entries) @test(sake::guests gl2inverse::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn analysed(&self) -> (Shape, Made) {
        let Matrix([[m0, m1, m2, m3], [m4, m5, m6, m7], [m8, m9, m10, m11], [m12, m13, m14, m15]]) = *self;
        let mut made = if [m12, m13, m14] == [0.0; 3] { Made::default() } else { Made::TRANSLATION };
        let flat = [m2, m3, m6, m7, m8, m9, m11, m14] == [0.0; 8] && [m10, m15] == [1.0; 2];
        if flat && [m1, m4, m12, m13] == [0.0; 4] && [m0, m5] == [1.0; 2] {
            return (Shape::Identity, made);
        }
        if flat && [m1, m4] == [0.0; 2] {
            if [m0, m5] != [1.0; 2] {
                made = made.with(Made::GENERAL_SCALE);
            }
            return (Shape::Unturned, made);
        }
        if flat {
            let (first, second, both) = (m0 * m0 + m1 * m1, m4 * m4 + m5 * m5, m0 * m4 + m1 * m5);
            if !near(first - 1.0) || !near(second - 1.0) {
                made = made.with(Made::GENERAL_SCALE);
            }
            return (Shape::Affine, made.with(if near(both) { Made::ROTATION } else { Made::GENERAL_3D }));
        }
        if [m3, m7, m11] == [0.0; 3] && m15 == 1.0 {
            let (x, y, z) = ([m0, m1, m2], [m4, m5, m6], [m8, m9, m10]);
            let unturned = [m1, m2, m4, m6, m8, m9] == [0.0; 6];
            let (a, b, c) = if unturned { (m0, m5, m10) } else { (dot(x, x), dot(y, y), dot(z, z)) };
            if near(a - b) && near(a - c) {
                if !near(a - 1.0) {
                    made = made.with(Made::UNIFORM_SCALE);
                }
            } else {
                made = made.with(Made::GENERAL_SCALE);
            }
            if unturned {
                return (Shape::Unturned, made);
            }
            let square = near(dot(x, y)) && {
                let off = [m1 * m6 - m2 * m5 - m8, m2 * m4 - m0 * m6 - m9, m0 * m5 - m1 * m4 - m10];
                dot(off, off) < 1.0e-6 * 1.0e-6
            };
            return (Shape::Affine, made.with(if square { Made::ROTATION } else { Made::GENERAL_3D }));
        }
        (Shape::General, made.with(Made::GENERAL))
    }

    /// 呼び出しが積み上げた種類 `made` から決まる形。
    ///
    /// # 契約
    /// - 後: 種類が無ければ単位行列、回転とゆがみが無ければ拡大と平行移動だけ、射影などがあればそのほか @test(made_kinds_accumulate)
    #[must_use]
    pub(crate) const fn shaped(made: Made) -> Shape {
        let unturned = Made::TRANSLATION.with(Made::UNIFORM_SCALE).with(Made::GENERAL_SCALE);
        if made.within(Made::NONE) {
            Shape::Identity
        } else if made.within(unturned) {
            Shape::Unturned
        } else if made.within(unturned.with(Made::ROTATION).with(Made::GENERAL_3D)) {
            Shape::Affine
        } else {
            Shape::General
        }
    }

    /// 形と種類で作り方を選んだ逆行列の転置 (左上の 3x3 が `gl_NormalMatrix`、4x4 が切り取る面などを目の座標にする行列)。
    ///
    /// # 契約
    /// - 拒む: 逆の無い行列は `None` @test(inverses_follow_the_shape)
    /// - 後: 単位行列はそのまま、拡大と平行移動だけなら対角の逆数と平行移動の打ち消し、下の行が (0, 0, 0, 1) の行列は、ゆがみも
    ///   向きごとの拡大も無ければ転置 (同じ拡大は長さの二乗で割る)、あれば 3x3 の余因子、他は 4x4 の掃き出し法
    ///   @test(inverses_follow_the_shape) @test(sake::guests gl2inverse::the_default_host_matches_windows) @test(sake::guests gl2plane::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn inverse_by_pack(&self, shape: Shape, made: Made) -> Option<Matrix> {
        let Matrix([[m0, m1, m2, _], [m4, m5, m6, _], [m8, m9, m10, _], [x, y, z, _]]) = *self;
        let shifted = made.any(Made::TRANSLATION);
        match shape {
            Shape::Identity => Some(Matrix::IDENTITY),
            Shape::Unturned if [m0, m5, m10].contains(&0.0) => None,
            Shape::Unturned => {
                let rows = [[1.0 / m0, 0.0, 0.0], [0.0, 1.0 / m5, 0.0], [0.0, 0.0, 1.0 / m10]];
                Some(Matrix::from_rows(rows, if shifted { [x, y, z] } else { [0.0; 3] }))
            }
            Shape::Affine if made.any(Made::GENERAL.with(Made::GENERAL_SCALE).with(Made::GENERAL_3D).with(Made::PERSPECTIVE)) => {
                Some(Matrix::from_rows(self.by_cofactors()?, [x, y, z]))
            }
            Shape::Affine => {
                let transposed = [[m0, m1, m2], [m4, m5, m6], [m8, m9, m10]];
                let rows = if made.any(Made::UNIFORM_SCALE) {
                    let squared = dot([m0, m4, m8], [m0, m4, m8]);
                    if squared == 0.0 {
                        return None;
                    }
                    let scale = 1.0 / squared;
                    transposed.map(|row| row.map(|part| scale * part))
                } else if made.any(Made::ROTATION) {
                    transposed
                } else {
                    let [first, second, third, _] = Matrix::IDENTITY.0;
                    [first, second, third].map(|[a, b, c, _]| [a, b, c])
                };
                Some(Matrix::from_rows(rows, if shifted { [x, y, z] } else { [0.0; 3] }))
            }
            Shape::General => self.normal_matrix(),
        }
    }

    /// 逆行列の左上の 3x3 の行 `rows` と平行移動 `shift` から、逆行列の転置を作る。
    fn from_rows(rows: [[f32; 3]; 3], shift: [f32; 3]) -> Matrix {
        let [first, second, third] = rows.map(|row| {
            let [a, b, c] = row;
            [a, b, c, if shift == [0.0; 3] { 0.0 } else { -dot(shift, row) }]
        });
        Matrix([first, second, third, [0.0, 0.0, 0.0, 1.0]])
    }

    /// 左上の 3x3 の余因子による逆行列の行。行列式は正の項と負の項を分けて足す。
    fn by_cofactors(&self) -> Option<[[f32; 3]; 3]> {
        let Matrix([[m0, m1, m2, _], [m4, m5, m6, _], [m8, m9, m10, _], _]) = *self;
        let terms = [m0 * m5 * m10, m1 * m6 * m8, m2 * m4 * m9, -m2 * m5 * m8, -m1 * m4 * m10, -m0 * m6 * m9];
        let (mut above, mut below) = (0.0f32, 0.0f32);
        for term in terms {
            if term >= 0.0 {
                above += term;
            } else {
                below += term;
            }
        }
        let det = above + below;
        if det == 0.0 {
            return None;
        }
        let scale = 1.0 / det;
        Some([
            [(m5 * m10 - m6 * m9) * scale, -(m4 * m10 - m6 * m8) * scale, (m4 * m9 - m5 * m8) * scale],
            [-(m1 * m10 - m2 * m9) * scale, (m0 * m10 - m2 * m8) * scale, -(m0 * m9 - m1 * m8) * scale],
            [(m1 * m6 - m2 * m5) * scale, -(m0 * m6 - m2 * m4) * scale, (m0 * m5 - m1 * m4) * scale],
        ])
    }
}

#[cfg(test)]
mod tests;
