//! テクスチャと頂点の色の合わせ方 (glTexEnv。kikizake の opengl の tex-open-env-*・tex-draw-env-*、Windows 実機)。

use sake_save::Save;
use crate::command::Given;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::texture::{INVERSE, chosen};
use crate::value::Value;

gl_enum! {
    /// 合わせ方 (GL_TEXTURE_ENV_MODE)。
    Blend {
        /// 決めた色と混ぜる。
        Mix = 0xbe2,
        /// 置き換える。
        Replace = 0x1e01,
        /// 掛ける。
        Modulate = 0x2100,
        /// テクスチャのアルファで重ねる。
        Decal = 0x2101,
    }
}

gl_enum! {
    /// 合わせ方の値の名前 (glTexEnv)。
    EnvName {
        /// 合わせ方。
        Mode = 0x2200,
        /// 混ぜる色。
        Color = 0x2201,
    }
}

/// 合わせ方の先 (GL_TEXTURE_ENV)。
const TARGET: u32 = 0x2300;

/// 合わせ方と、混ぜる色。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Env {
    /// 合わせ方。
    #[save(1)]
    pub mode: Blend,
    /// 混ぜる色。面の形式によらず 255 を掛けた値で覚える。
    #[save(2)]
    color: [f32; 4],
}

impl Env {
    /// 作ったときの値。
    pub const START: Env = Env { mode: Blend::Modulate, color: [0.0; 4] };

    /// 名前 `name` の値を変える (glTexEnv)。
    ///
    /// # 契約
    /// - 拒む: 知らない語と、一つの数で渡した色は [`GlError::InvalidEnum`]
    /// - 後: その値だけが変わる。色は 0 から 1 に止める @test(sake-gl texture::tests::environments_are_read_back)
    /// - 失敗: 何も変えない @test(sake-gl texture::tests::environments_are_read_back)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Given) -> Result<(), GlError>)]
    pub fn set(&mut self, target: u32, name: u32, value: Given) -> Result<(), GlError> {
        match (target, EnvName::new(name)) {
            (TARGET, Some(EnvName::Mode)) => self.mode = Blend::new(chosen(value.first())).ok_or(GlError::InvalidEnum)?,
            (TARGET, Some(EnvName::Color)) => self.color = value.many()?.map(|part| part.clamp(0.0, 1.0) * 255.0),
            _ => return Err(GlError::InvalidEnum),
        }
        Ok(())
    }

    /// 名前 `name` の値 (glGetTexEnv)。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: 色は 255 の逆数を掛けた値 @test(sake-gl texture::tests::environments_are_read_back)
    pub fn get(&self, target: u32, name: u32) -> Result<Vec<Value>, GlError> {
        match (target, EnvName::new(name)) {
            (TARGET, Some(EnvName::Mode)) => Ok(vec![Value::Int(self.mode.word().cast_signed())]),
            (TARGET, Some(EnvName::Color)) => Ok(self.color.map(|part| Value::Color(part * INVERSE)).to_vec()),
            _ => Err(GlError::InvalidEnum),
        }
    }
}
