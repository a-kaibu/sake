//! 数の渡し方と、並びで渡す値の名前。

use super::*;

/// 数の渡し方。値が四つの名前 (色・位置・向き) は、番地で渡す呼び出しだけが受け付ける。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub enum Given {
    /// 一つの数 (glLightf など)。
    #[save(1)]
    One(#[save(1)] f32),
    /// 番地の先の数 (glLightfv など)。名前の読まない分は 0。
    #[save(2)]
    Many(#[save(1)] [f32; 4]),
}

impl Given {
    /// 最初の数。
    ///
    /// # 契約
    /// - 後: 渡された一つの数か、並びの最初の数 @test(vector_names_need_a_vector)
    #[must_use]
    pub const fn first(self) -> f32 {
        match self {
            Given::One(value) | Given::Many([value, _, _, _]) => value,
        }
    }

    /// 四つの数。
    ///
    /// # 契約
    /// - 拒む: 一つの数で渡されたら [`GlError::InvalidEnum`]
    /// - 後: 並びの四つの数 @test(vector_names_need_a_vector)
    pub(crate) const fn many(self) -> Result<[f32; 4], GlError> {
        match self {
            Given::Many(values) => Ok(values),
            Given::One(_) => Err(GlError::InvalidEnum),
        }
    }
}

gl_enum! {
    /// 光の、並びで渡す値 (glLightfv)。
    LightVector {
        /// 環境光。
        Ambient = 0x1200,
        /// 拡散光。
        Diffuse = 0x1201,
        /// 鏡面光。
        Specular = 0x1202,
        /// 位置。
        Position = 0x1203,
        /// 円錐の向き。
        SpotDirection = 0x1204,
    }
}
