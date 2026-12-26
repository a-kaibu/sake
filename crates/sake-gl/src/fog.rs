//! 霧の状態 (glFog、kikizake の opengl の fog-*、Windows 実機)。

use sake_save::Save;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::number::truncated;

gl_enum! {
    /// 霧の濃さの式 (GL_FOG_MODE)。
    FogMode {
        /// `e^(-濃さ * 距離)`。
        Exp = 0x800,
        /// `e^(-(濃さ * 距離)^2)`。
        Exp2 = 0x801,
        /// 始まりと終わりの間を直線で。
        Linear = 0x2601,
    }
}

gl_enum! {
    /// glFog の、一つの数で変える値。
    FogScalar {
        /// 色の番号。
        Index = 0xb61,
        /// 濃さ。
        Density = 0xb62,
        /// 直線の始まり。
        Start = 0xb63,
        /// 直線の終わり。
        End = 0xb64,
        /// 濃さの式。
        Mode = 0xb65,
    }
}

/// 霧 (GL_FOG_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Fog {
    /// 濃さの式。
    #[save(1)]
    pub mode: FogMode,
    /// 濃さ。
    #[save(2)]
    pub density: f32,
    /// 直線の始まり。
    #[save(3)]
    pub start: f32,
    /// 直線の終わり。
    #[save(4)]
    pub end: f32,
    /// 色の番号。
    #[save(5)]
    pub index: f32,
    /// 色 (0 から 1)。
    #[save(6)]
    pub color: [f32; 4],
}

impl Fog {
    /// 初めの霧 (仕様の表 6.8)。
    pub const START: Fog = Fog { mode: FogMode::Exp, density: 1.0, start: 0.0, end: 1.0, index: 0.0, color: [0.0; 4] };

    /// 一つの数で値を変える。式は、数を整数に切り捨てた語で選ぶ。
    ///
    /// # 契約
    /// - 拒む: 式でない語は [`GlError::InvalidEnum`]、負の濃さは [`GlError::InvalidValue`] @test(fog_values_are_checked)
    /// - 後: その値だけが変わる @test(fog_values_are_checked)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(fog_values_are_checked)
    pub fn set(&mut self, which: FogScalar, value: f32) -> Result<(), GlError> {
        match which {
            FogScalar::Index => self.index = value,
            FogScalar::Density if value < 0.0 => return Err(GlError::InvalidValue),
            FogScalar::Density => self.density = value,
            FogScalar::Start => self.start = value,
            FogScalar::End => self.end = value,
            FogScalar::Mode => self.mode = u32::try_from(truncated(value)).ok().and_then(FogMode::new).ok_or(GlError::InvalidEnum)?,
        }
        Ok(())
    }

    /// 色を変える。
    ///
    /// # 契約
    /// - 後: 成分を 0 から 1 にした色 @test(fog_values_are_checked)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの色でも
    #[flux_rs::spec(fn(&mut Self, [f32; 4]))]
    pub(crate) fn set_color(&mut self, color: [f32; 4]) {
        self.color = color.map(|part| part.clamp(0.0, 1.0));
    }

    /// 目の座標の奥行き `z` の所の、元の色の残る割合。
    ///
    /// # 契約
    /// - 後: 奥行きの大きさを距離とした式の値を 0 から 1 にしたもの。数でない値は 0 @test(colors_fade_into_the_fog)
    #[must_use]
    pub fn factor(&self, z: f32) -> f32 {
        let distance = z.abs();
        let thick = self.density * distance;
        let left = match self.mode {
            FogMode::Linear => (self.end - distance) / (self.end - self.start),
            FogMode::Exp => libm::expf(-thick),
            FogMode::Exp2 => libm::expf(-thick * thick),
        };
        if left.is_nan() { 0.0 } else { left.clamp(0.0, 1.0) }
    }

    /// 色 `color` の、割合 `factor` だけ残って霧に混ざった色。`indexed` なら初めの値が色の番号。
    ///
    /// # 契約
    /// - 後: 色は二つの色の間の色でアルファは同じ、番号は霧の番号を残りの割合だけ足した番号 @test(colors_fade_into_the_fog)
    ///
    /// 篩型で絞らない: どの色でも
    #[must_use]
    pub(crate) fn over(&self, [red, green, blue, alpha]: [f32; 4], factor: f32, indexed: bool) -> [f32; 4] {
        if indexed {
            return [red + (1.0 - factor) * self.index, 0.0, 0.0, 0.0];
        }
        let [fog_red, fog_green, fog_blue, _] = self.color;
        let mix = |color: f32, fog: f32| factor * color + (1.0 - factor) * fog;
        [mix(red, fog_red), mix(green, fog_green), mix(blue, fog_blue), alpha]
    }
}

#[cfg(test)]
mod tests {
    use super::{Fog, FogMode, FogScalar};
    use crate::error::GlError;

    #[test]
    fn fog_values_are_checked() {
        let mut fog = Fog::START;
        assert_eq!(fog.set(FogScalar::Density, -0.5), Err(GlError::InvalidValue));
        assert_eq!([0.0, -1.0, 2050.0].map(|mode| fog.set(FogScalar::Mode, mode)), [Err(GlError::InvalidEnum); 3]);
        assert_eq!(fog, Fog::START);
        for (which, value) in [(FogScalar::Index, -1.0), (FogScalar::Density, 2.0), (FogScalar::Start, -3.0), (FogScalar::End, 4.0), (FogScalar::Mode, 9729.5)] {
            fog.set(which, value).unwrap();
        }
        fog.set_color([-1.0, 0.25, 1.0, 2.0]);
        assert_eq!(fog, Fog { mode: FogMode::Linear, density: 2.0, start: -3.0, end: 4.0, index: -1.0, color: [0.0, 0.25, 1.0, 1.0] });
    }

    #[test]
    fn colors_fade_into_the_fog() {
        let mut fog = Fog { mode: FogMode::Linear, start: 1.0, end: 3.0, index: 8.0, color: [1.0, 0.0, 0.5, 0.0], ..Fog::START };
        assert_eq!([0.0, -2.0, 5.0].map(|z| fog.factor(z)), [1.0, 0.5, 0.0]);
        assert_eq!((fog.over([0.0, 1.0, 0.5, 0.25], 0.5, false), fog.over([4.0; 4], 0.75, true)), ([0.5, 0.5, 0.5, 0.25], [6.0, 0.0, 0.0, 0.0]));
        fog.end = 1.0;
        assert_eq!(fog.factor(1.0), 0.0);
        let at = |mode| Fog { mode, density: 2.0, ..fog }.factor(0.5);
        assert_eq!([at(FogMode::Exp), at(FogMode::Exp2)], [libm::expf(-1.0); 2]);
    }
}
