//! 行列 (GpMatrix) の計算の規則 (ゲストのメモリに触れない純な関数)。
//!
//! 規則は Windows 実機の格子 (guest/gdipmat.c: 選んだ行列と疑似乱数の行列を全ての関数に通した出力、guest/gdipmat.golden) から決めた。
//! 式の順序と括弧は、丸めた後のビットが全ての行で Windows と同じになる形で、入れ替えると下の桁が変わる。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_vector::real::Real;
use crate::Point;

mod transform;

/// 平面のアフィン変換。点 (x, y) を (x m11 + y m21 + dx, x m12 + y m22 + dy) へ移す。`==` はビットの一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Matrix {
    /// x の、x への係数。
    #[save(1)]
    pub m11: Real,
    /// x の、y への係数。
    #[save(2)]
    pub m12: Real,
    /// y の、x への係数。
    #[save(3)]
    pub m21: Real,
    /// y の、y への係数。
    #[save(4)]
    pub m22: Real,
    /// x の移動。
    #[save(5)]
    pub dx: Real,
    /// y の移動。
    #[save(6)]
    pub dy: Real,
}

/// 変えるものの順 (`GpMatrixOrder`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// 今の行列の前に効く (MatrixOrderPrepend)。
    Prepend,
    /// 今の行列の後に効く (MatrixOrderAppend)。
    Append,
}

impl Order {
    /// ゲストの番号 `raw` の順。
    ///
    /// # 契約
    /// - 拒む: 0 と 1 の他は `None` @kani(gdiplus_matrix_order)
    /// - 後: 0 は前、1 は後
    #[must_use]
    pub const fn of(raw: u32) -> Option<Order> {
        match raw {
            0 => Some(Order::Prepend),
            1 => Some(Order::Append),
            _ => None,
        }
    }
}

/// 点を変換する式の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 恒等。
    Same,
    /// 移動だけ。
    Move,
    /// 軸に沿った拡大と移動。
    Scale,
    /// 他。
    Any,
}

/// 種類の判定の許容の幅。係数の大きさの最大に対する比で、1 との差にはそのまま使う。
const TOLERANCE: Real = Real::from_bits(0x3a1c_4000);
/// 潰れた長方形とされる行列式の境 (2^-23)。これより小さい大きさは潰れている。
const FLAT: Real = Real::from_bits(0x3400_0000);

/// 二つの積の和 `a b + c d`。
///
/// # 契約
/// - 後: 積と和をそれぞれ単精度に丸めた数 @test(the_rules_match_the_windows_grid)
fn dot(a: Real, b: Real, c: Real, d: Real) -> Real {
    a * b + c * d
}

/// 二つの積の差 `a b - c d`。
///
/// # 契約
/// - 後: 積と差をそれぞれ単精度に丸めた数 @test(the_rules_match_the_windows_grid)
fn cross(a: Real, b: Real, c: Real, d: Real) -> Real {
    a * b - c * d
}

impl Matrix {
    /// 恒等。
    pub const IDENTITY: Matrix = Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO]);

    /// 要素の並び (m11, m12, m21, m22, dx, dy) から。
    #[must_use]
    pub const fn of([m11, m12, m21, m22, dx, dy]: [Real; 6]) -> Matrix {
        Matrix { m11, m12, m21, m22, dx, dy }
    }

    /// 要素の並び。
    ///
    /// # 契約
    /// - 後: [`Matrix::of`] に渡せば同じ行列になる並び @kani(gdiplus_matrix_elements)
    #[must_use]
    pub const fn elements(&self) -> [Real; 6] {
        [self.m11, self.m12, self.m21, self.m22, self.dx, self.dy]
    }

    /// 点を変換する式の種類。
    ///
    /// # 契約
    /// - 後: m12 と m21 が、係数の大きさの最大の [`TOLERANCE`] 倍より小さければ軸に沿い、その上で m11 と m22 の 1 との差が [`TOLERANCE`] より小さければ移動、さらに移動が 0 なら恒等 @test(the_rules_match_the_windows_grid)
    fn kind(&self) -> Kind {
        let mut largest = self.m11.abs();
        for size in [self.m12.abs(), self.m21.abs(), self.m22.abs()] {
            if largest.below(size) {
                largest = size;
            }
        }
        let slack = TOLERANCE * largest;
        if !(self.m12.abs().below(slack) && self.m21.abs().below(slack)) {
            return Kind::Any;
        }
        let near_one = |scale: Real| (scale - Real::ONE).abs().below(TOLERANCE);
        if !(near_one(self.m11) && near_one(self.m22)) {
            return Kind::Scale;
        }
        if self.dx.equals(Real::ZERO) && self.dy.equals(Real::ZERO) { Kind::Same } else { Kind::Move }
    }

    /// 恒等とされるか (GdipIsMatrixIdentity)。点とベクトルを変えない。
    ///
    /// # 契約
    /// - 後: 種類が恒等なら真 @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.kind() == Kind::Same
    }

    /// 要素が全て数として等しいか (GdipIsMatrixEqual)。
    ///
    /// # 契約
    /// - 後: 許容の幅は無く、0 と -0 は等しく、NaN のある行列は何とも等しくない @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn equals(&self, other: &Matrix) -> bool {
        self.elements().iter().zip(&other.elements()).all(|(a, b)| a.equals(*b))
    }

    /// 点を変換する。
    ///
    /// # 契約
    /// - 後: 種類ごとの式の点。恒等なら `point` のまま @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn point(&self, point: Point) -> Point {
        let Point { x, y } = point;
        match self.kind() {
            Kind::Same => point,
            Kind::Move => Point { x: self.dx + x, y: self.dy + y },
            Kind::Scale => Point { x: self.m11 * x + self.dx, y: self.m22 * y + self.dy },
            Kind::Any => Point { x: dot(x, self.m11, y, self.m21) + self.dx, y: dot(x, self.m12, y, self.m22) + self.dy },
        }
    }

    /// ベクトルを変換する (移動を加えない)。
    ///
    /// # 契約
    /// - 後: 恒等なら `vector` のまま、他は四つの係数の式 @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn vector(&self, vector: Point) -> Point {
        let Point { x, y } = vector;
        if self.is_identity() {
            return vector;
        }
        Point { x: dot(x, self.m11, y, self.m21), y: dot(x, self.m12, y, self.m22) }
    }

    /// `self` の後に `next` が効く積。
    ///
    /// # 契約
    /// - 後: 点を `self`、`next` の順に変換する行列 @test(the_rules_match_the_windows_grid)
    fn then(&self, next: &Matrix) -> Matrix {
        Matrix {
            m11: dot(self.m11, next.m11, self.m12, next.m21),
            m12: dot(self.m11, next.m12, self.m12, next.m22),
            m21: dot(self.m21, next.m11, self.m22, next.m21),
            m22: dot(self.m21, next.m12, self.m22, next.m22),
            dx: dot(self.dx, next.m11, self.dy, next.m21) + next.dx,
            dy: dot(self.dx, next.m12, self.dy, next.m22) + next.dy,
        }
    }

    /// 両方向に同じ正の倍率の拡大と移動だけの変換の、倍率と移動。
    ///
    /// # 契約
    /// - 拒む: 回転や傾きのある変換と、縦と横の倍率が違うか正でない変換は `None` @test(sake_gdiplus_rules::matrix::tests::only_an_even_scale_is_uniform)
    #[must_use]
    pub fn uniform(&self) -> Option<(Real, Point)> {
        let [m11, m12, m21, m22, dx, dy] = self.elements();
        let even = m11.equals(m22) && Real::ZERO.below(m11) && m12.equals(Real::ZERO) && m21.equals(Real::ZERO);
        even.then_some((m11, Point { x: dx, y: dy }))
    }

    /// 移動だけの変換の移動 (dx, dy)。
    ///
    /// # 契約
    /// - 拒む: 拡大や回転や傾きのある変換は `None` @test(sake_gdiplus_rules::matrix::tests::only_a_translation_is_a_shift)
    #[must_use]
    pub fn shift(&self) -> Option<Point> {
        let [m11, m12, m21, m22, dx, dy] = self.elements();
        let straight = m11.equals(Real::ONE) && m22.equals(Real::ONE) && m12.equals(Real::ZERO) && m21.equals(Real::ZERO);
        straight.then_some(Point { x: dx, y: dy })
    }

    /// 長方形 (x, y, 幅, 高さ) を移した長方形。
    ///
    /// # 契約
    /// - 拒む: 回転か傾きのある変換は `None`
    /// - 後: 向きを返す拡大では左上と幅か高さの符号を入れ替える。元の幅と高さが正なら結果も負にならない @test(sake_gdiplus_rules::matrix::tests::a_mirrored_rectangle_keeps_its_size_positive)
    #[must_use]
    pub fn placed([x, y, width, height]: [Real; 4], by: &Matrix) -> Option<[Real; 4]> {
        let side = |at: Real, size: Real, scale: Real, moved: Real| {
            let (at, size) = (at * scale + moved, size * scale);
            if scale.below(Real::ZERO) { (at + size, -size) } else { (at, size) }
        };
        let straight = by.m12.equals(Real::ZERO) && by.m21.equals(Real::ZERO);
        let (left, across) = side(x, width, by.m11, by.dx);
        let (top, down) = side(y, height, by.m22, by.dy);
        straight.then_some([left, top, across, down])
    }

    /// 長方形 (x, y, 幅, 高さ) の左上・右上・左下を `places` の三点へ移す行列 (GdipCreateMatrix3)。
    ///
    /// # 契約
    /// - 拒む: 行列式の大きさが [`FLAT`] より小さければ (潰れた長方形) `None`
    /// - 後: 三点を通る変換。位置が大きさよりずっと大きい長方形では、行列式の丸めの誤差がそのまま残る。掛ける順は NaN の内容を決める @test(the_rules_match_the_windows_grid) @test(the_line_shapes_match_the_windows_grid)
    #[must_use]
    pub fn onto([x, y, width, height]: [Real; 4], [origin, right, below]: [Point; 3]) -> Option<Matrix> {
        let corner = cross(x + width, y + height, x, y);
        let determinant = corner + cross(-height, x, y, width);
        if determinant.abs().below(FLAT) {
            return None;
        }
        let ratio = Real::ONE / determinant;
        let along = |size: Real, to: Real, from: Real| dot(size, to, -size, from) * ratio;
        let shift = |from: Real, at_right: Real, at_below: Real| (dot(-x * height, at_right, corner, from) + -y * width * at_below) * ratio;
        Some(Matrix {
            m11: along(height, right.x, origin.x),
            m12: along(height, right.y, origin.y),
            m21: along(width, below.x, origin.x),
            m22: along(width, below.y, origin.y),
            dx: shift(origin.x, right.x, below.x),
            dy: shift(origin.y, right.y, below.y),
        })
    }
}
