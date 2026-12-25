//! ブラシの値のうち、塗る計算が使うもの。

use sake_save::Save;
use crate::real::Real;

/// どのブラシにもある値 (D2D1_BRUSH_PROPERTIES)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Look {
    /// 濃さ。
    #[save(1)]
    pub opacity: Real,
    /// 変換。
    #[save(2)]
    pub matrix: [Real; 6],
}

impl Look {
    /// 記述を渡さないブラシの値。
    pub const PLAIN: Look = Look { opacity: Real::ONE, matrix: [Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO] };
}
