//! 投影の呼び出しの引数。

use sake_save::Save;

use core::cmp::Ordering;

use crate::error::GlError;

/// 投影の六つの面 (glOrtho と glFrustum の引数)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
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
