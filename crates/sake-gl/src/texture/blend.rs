//! テクスチャと頂点の色の合わせ方 (glTexEnv。kikizake の opengl の tex-open-env-*・tex-draw-env-*、Windows 実機)。

use crate::query::Ask;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::command::Given;
use crate::error::GlError;
use crate::light::Scales;
use crate::names::gl_enum;
use crate::shape::corner::zip;
use crate::texture::level::Base;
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
        /// 色を足す (2.x の GL_ADD)。
        Add = 0x104,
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

/// 値の名前 `name` に `value` を与えると、合わせ方が GL_ADD になるか。
pub(crate) const fn adds(name: u32, value: &Given) -> bool {
    name == EnvName::Mode.word() && chosen(value.first()) == Blend::Add.word()
}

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
    #[flux_rs::spec(fn(&mut Self, Ask, Given) -> Result<(), GlError>)]
    pub fn set(&mut self, Ask { of: target, name }: Ask, value: Given) -> Result<(), GlError> {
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
    pub fn get(&self, Ask { of: target, name }: Ask) -> Result<Vec<Value>, GlError> {
        match (target, EnvName::new(name)) {
            (TARGET, Some(EnvName::Mode)) => Ok(vec![Value::Int(self.mode.word().cast_signed())]),
            (TARGET, Some(EnvName::Color)) => Ok(self.color.map(|part| Value::Color(part * INVERSE)).to_vec()),
            _ => Err(GlError::InvalidEnum),
        }
    }

    /// 成分 `base` のテクスチャを合わせても、色が変わらない組か (表 3.17 で定まらない Decal)。
    ///
    /// # 契約
    /// - 後: Decal の、赤緑青の形式でないものだけが真 @test(sake-gl texture::cloth::tests::environments_follow_the_table)
    #[must_use]
    pub(crate) const fn leaves(&self, base: Base) -> bool {
        matches!(self.mode, Blend::Decal) && !matches!(base, Base::Rgb | Base::Rgba)
    }

    /// 成分 `base` のテクスチャを混ぜずに形に貼ると、頂点のアルファを残さず 0 にする組か (GDI Generic)。
    ///
    /// # 契約
    /// - 後: Replace の、アルファの無い色の形式だけが真 @test(sake-gl texture::cloth::tests::environments_follow_the_table)
    #[must_use]
    pub(crate) const fn drops(&self, base: Base) -> bool {
        matches!(self.mode, Blend::Replace) && matches!(base, Base::Rgb | Base::Luminance)
    }

    /// 倍率を掛けた色 `color` と、成分 `base` のテクスチャの 0 から 1 の色 `texel` を合わせる。
    ///
    /// # 契約
    /// - 後: OpenGL 1.1 の表 3.17 の、倍率を掛けた色。明るさと強さは赤の値を使う @test(sake-gl texture::cloth::tests::environments_follow_the_table)
    #[must_use]
    pub(crate) fn over(&self, base: Base, color: [f32; 4], texel: [f32; 4], scales: Scales) -> [f32; 4] {
        let ([red, green, blue, alpha], scales) = (texel, scales.get());
        let parts = match base {
            Base::Alpha => [None, None, None, Some(alpha)],
            Base::Luminance => [Some(red), Some(red), Some(red), None],
            Base::LuminanceAlpha => [Some(red), Some(red), Some(red), Some(alpha)],
            Base::Intensity => [Some(red); 4],
            Base::Rgb => [Some(red), Some(green), Some(blue), None],
            Base::Rgba => [Some(red), Some(green), Some(blue), Some(alpha)],
            Base::Index => [None; 4],
        };
        match self.mode {
            // 色は足して最も大きい値に止め、アルファは掛ける (明るさの貼り物はアルファも足す)。
            Blend::Add => {
                let sum = each(parts, color, scales, |own, texel, scale| (own + texel * scale).min(scale));
                let [red, green, blue, strong] = sum;
                let [.., held] = color;
                let [.., cover] = parts;
                [red, green, blue, if base == Base::Intensity { strong } else { cover.map(|cover| held * cover).absent(Absent::NotFound, held) }]
            }
            Blend::Modulate => each(parts, color, scales, |own, texel, _| own * texel),
            Blend::Replace => each(parts, color, scales, |_, texel, scale| scale * texel),
            Blend::Decal => match base {
                Base::Rgb => each(parts, color, scales, |_, texel, scale| scale * texel),
                Base::Rgba => {
                    let [.., held] = color;
                    let [red, green, blue, _] = each(parts, color, scales, |own, texel, scale| (alpha * texel) * scale + (1.0 - alpha) * own);
                    [red, green, blue, held]
                }
                Base::Alpha | Base::Luminance | Base::LuminanceAlpha | Base::Intensity | Base::Index => color,
            },
            Blend::Mix => {
                let other = zip(self.color, scales, |part, scale| part * (scale / 255.0));
                let mixed = |own: f32, texel: f32, other: f32| (1.0 - texel) * own + texel * other;
                let ([red, green, blue, strong], [.., own], [.., cover]) = (each(parts, color, other, mixed), color, parts);
                [red, green, blue, if base == Base::Intensity { strong } else { cover.map(|cover| own * cover).absent(Absent::NotFound, own) }]
            }
        }
    }
}

/// 色 `own` の、テクスチャの値のある成分だけを `make` で作り直す。
///
/// # 契約
/// - 後: 値の無い成分は `own` のまま @test(sake-gl texture::cloth::tests::environments_follow_the_table)
fn each<F: Fn(f32, f32, f32) -> f32>(parts: [Option<f32>; 4], own: [f32; 4], with: [f32; 4], make: F) -> [f32; 4] {
    let ([a, b, c, d], [red, green, blue, alpha], [e, f, g, h]) = (parts, own, with);
    let one = |part: Option<f32>, own: f32, with: f32| part.map(|part| make(own, part, with)).absent(Absent::NotFound, own);
    [one(a, red, e), one(b, green, f), one(c, blue, g), one(d, alpha, h)]
}
