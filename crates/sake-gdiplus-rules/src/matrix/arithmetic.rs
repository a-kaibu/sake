//! プロセスのビット幅で選ぶ丸めの向き ([`Arithmetic`]) で、行列の関数の計算をする。

use sake_vector::real::{Lowered, Real, Single};

use super::{Matrix, Order};
use crate::Point;
pub use crate::arithmetic::Arithmetic;

/// 行列を書き換える、回転の他の計算。
#[derive(Clone, Copy, Debug)]
pub enum Change {
    /// GdipMultiplyMatrix。
    Multiply(Matrix, Order),
    /// GdipTranslateMatrix。
    Translate(Real, Real, Order),
    /// GdipScaleMatrix。
    Scale(Real, Real, Order),
    /// GdipShearMatrix。
    Shear(Real, Real, Order),
    /// GdipInvertMatrix。
    Invert,
}

/// 行列が移すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    /// 点 (移動を加える)。
    Points,
    /// ベクトル (移動を加えない)。
    Vectors,
}

/// 点を一つ移す計算。
pub type Mover = fn(&Matrix, Point) -> Point;

/// `matrix` を数 `N` で `change` した行列。逆の無い行列の逆は `None`。
fn changed<N: Single>(matrix: &Matrix, change: Change) -> Option<Matrix> {
    let matrix = matrix.computed_in::<N>();
    let changed = match change {
        Change::Multiply(by, order) => Some(matrix.multiplied(&by.computed_in(), order)),
        Change::Translate(x, y, order) => Some(matrix.translated(x, y, order)),
        Change::Scale(x, y, order) => Some(matrix.scaled(x, y, order)),
        Change::Shear(x, y, order) => Some(matrix.sheared(x, y, order)),
        Change::Invert => matrix.inverted(),
    };
    changed.map(|matrix| matrix.computed_in())
}

/// `carried` を数 `N` で移す計算。
fn mover<N: Single>(carried: Carried) -> Mover {
    match carried {
        Carried::Points => |matrix, point| matrix.computed_in::<N>().point(point),
        Carried::Vectors => |matrix, vector| matrix.computed_in::<N>().vector(vector),
    }
}

impl Arithmetic {
    /// `matrix` を `change` した行列。逆の無い行列の逆は `None`。
    #[must_use]
    pub fn changed(self, matrix: &Matrix, change: Change) -> Option<Matrix> {
        match self {
            Arithmetic::Nearest => changed::<Real>(matrix, change),
            Arithmetic::Lowered => changed::<Lowered>(matrix, change),
        }
    }

    /// `carried` を移す計算。
    #[must_use]
    pub fn mover(self, carried: Carried) -> Mover {
        match self {
            Arithmetic::Nearest => mover::<Real>(carried),
            Arithmetic::Lowered => mover::<Lowered>(carried),
        }
    }

    /// 恒等とされるか (GdipIsMatrixIdentity)。
    #[must_use]
    pub fn is_identity(self, matrix: &Matrix) -> bool {
        match self {
            Arithmetic::Nearest => matrix.is_identity(),
            Arithmetic::Lowered => matrix.computed_in::<Lowered>().is_identity(),
        }
    }

    /// 長方形の三つの角を `places` へ移す行列 (GdipCreateMatrix3)。潰れた長方形は `None`。
    #[must_use]
    pub fn onto(self, rect: [Real; 4], places: [Point; 3]) -> Option<Matrix> {
        match self {
            Arithmetic::Nearest => Matrix::<Real>::onto(rect, places),
            Arithmetic::Lowered => Matrix::<Lowered>::onto(rect, places).map(|matrix| matrix.computed_in()),
        }
    }
}

/// `world` の入れ物の中のワールド変換を、外の変換 `base` と合わせて、数 `N` で求める。
fn contained<N: Single>(world: &Matrix, base: &Matrix, dots: Real) -> Matrix {
    world.computed_in::<N>().contained(&base.computed_in(), dots).computed_in()
}

/// 長方形版の入れ物の外の変換を数 `N` で求める。
fn mapped<N: Single>([dst, src]: [[Real; 4]; 2], [src_dots, dots]: [Real; 2], world: &Matrix, base: &Matrix) -> Option<Matrix> {
    let mapping = Matrix::<N>::mapping(dst, src, src_dots)?;
    Some(mapping.mapped(&world.computed_in(), &base.computed_in(), dots).computed_in())
}

impl Arithmetic {
    /// 外の変換 `base` の中でワールド変換が `world` の時に開く入れ物の外の変換 ([`Matrix::contained`])。
    #[must_use]
    pub fn contained(self, world: &Matrix, base: &Matrix, dots: Real) -> Matrix {
        match self {
            Arithmetic::Nearest => contained::<Real>(world, base, dots),
            Arithmetic::Lowered => contained::<Lowered>(world, base, dots),
        }
    }

    /// 長方形版の入れ物の外の変換 ([`Matrix::mapping`] と [`Matrix::mapped`])。潰れた移す先は `None`。
    #[must_use]
    pub fn mapped(self, rects: [[Real; 4]; 2], lengths: [Real; 2], world: &Matrix, base: &Matrix) -> Option<Matrix> {
        match self {
            Arithmetic::Nearest => mapped::<Real>(rects, lengths, world, base),
            Arithmetic::Lowered => mapped::<Lowered>(rects, lengths, world, base),
        }
    }
}
