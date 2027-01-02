//! 光と材質の状態 (glLight・glLightModel・glMaterial・glColorMaterial、kikizake の opengl の light-*、Windows 実機)。

use sake_save::Save;
use crate::error::GlError;
use crate::format::{Format, Kind};
use crate::matrix::Matrix;
use crate::names::{Face, gl_enum};

mod color;
mod material;

pub use color::{Glow, Scales};
pub use material::{Material, MaterialColor, MaterialValue, Shininess, Tracked};

/// 光の数 (GL_MAX_LIGHTS)。
pub const LIGHTS: usize = 8;

gl_enum! {
    /// 光の一つの数の値。
    LightScalar {
        /// 鏡のような光の鋭さ (0 から 128)。
        SpotExponent = 0x1205,
        /// 光の円錐の角度 (0 から 90、または 180)。
        SpotCutoff = 0x1206,
        /// 距離によらない弱まり。
        ConstantAttenuation = 0x1207,
        /// 距離に比例する弱まり。
        LinearAttenuation = 0x1208,
        /// 距離の二乗に比例する弱まり。
        QuadraticAttenuation = 0x1209,
    }
}

/// 一つの光。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Light {
    /// 環境光。
    pub ambient: Glow,
    /// 拡散光。
    pub diffuse: Glow,
    /// 鏡面光。
    pub specular: Glow,
    /// 目の座標の位置。
    pub position: [f32; 4],
    /// 渡されたままの位置 (w を除く)。
    given: [f32; 3],
    /// 目の座標の円錐の向き。
    pub direction: [f32; 3],
    /// 鋭さ。
    pub exponent: f32,
    /// 円錐の角度。
    pub cutoff: f32,
    /// 距離の 0 次・1 次・2 次の弱まり。
    pub attenuation: [f32; 3],
}

impl Light {
    /// 初めの光。`first` は GL_LIGHT0 (拡散光と鏡面光が白)。
    ///
    /// # 契約
    /// - 後: 仕様の表 6.9 の初めの値 @test(lights_start_as_the_specification_says)
    #[must_use]
    pub const fn start(first: bool) -> Light {
        let black = Glow([0.0, 0.0, 0.0, 1.0]);
        let shine = if first { Glow([1.0; 4]) } else { black };
        Light { ambient: black, diffuse: shine, specular: shine, position: [0.0, 0.0, 1.0, 0.0], given: [0.0, 0.0, 1.0], direction: [0.0, 0.0, -1.0], exponent: 0.0, cutoff: 180.0, attenuation: [1.0, 0.0, 0.0] }
    }

    /// 数の値を変える。
    ///
    /// # 契約
    /// - 拒む: 負の値、128 を超える鋭さ、90 を超えて 180 でない角度は [`GlError::InvalidValue`] @test(light_scalars_have_ranges)
    /// - 後: その値だけが変わる @test(light_scalars_have_ranges)
    /// - 失敗: 何も変えない @test(light_scalars_have_ranges)
    pub fn set(&mut self, which: LightScalar, value: f32) -> Result<(), GlError> {
        let (most, special) = match which {
            LightScalar::SpotExponent => (128.0, None),
            LightScalar::SpotCutoff => (90.0, Some(180.0)),
            LightScalar::ConstantAttenuation | LightScalar::LinearAttenuation | LightScalar::QuadraticAttenuation => (f32::INFINITY, None),
        };
        if value < 0.0 || (value > most && special != Some(value)) {
            return Err(GlError::InvalidValue);
        }
        let [constant, linear, quadratic] = self.attenuation;
        match which {
            LightScalar::SpotExponent => self.exponent = value,
            LightScalar::SpotCutoff => self.cutoff = value,
            LightScalar::ConstantAttenuation => self.attenuation = [value, linear, quadratic],
            LightScalar::LinearAttenuation => self.attenuation = [constant, value, quadratic],
            LightScalar::QuadraticAttenuation => self.attenuation = [constant, linear, value],
        }
        Ok(())
    }

    /// 数の値。
    ///
    /// # 契約
    /// - 後: [`Light::set`] で入れた値 @test(light_scalars_have_ranges)
    #[must_use]
    pub const fn get(&self, which: LightScalar) -> f32 {
        let [constant, linear, quadratic] = self.attenuation;
        match which {
            LightScalar::SpotExponent => self.exponent,
            LightScalar::SpotCutoff => self.cutoff,
            LightScalar::ConstantAttenuation => constant,
            LightScalar::LinearAttenuation => linear,
            LightScalar::QuadraticAttenuation => quadratic,
        }
    }

    /// 位置を、物の座標の行列 `modelview` で目の座標にして覚える。
    ///
    /// # 契約
    /// - 後: 列ごとに単精度で足した積。x と y だけを混ぜる行列では、x と y の平行移動に w を掛けず、先に足す @test(light_positions_follow_the_xy_path)
    #[flux_rs::spec(fn(&mut Self, [f32; 4], &Matrix))]
    pub fn place(&mut self, position: [f32; 4], modelview: &Matrix) {
        let [x, y, z, _] = position;
        let [_, _, depth, w] = modelview.apply(position);
        self.given = [x, y, z];
        self.position = if modelview.mixes_only_xy() {
            let Matrix([[ax, ay, _, _], [bx, by, _, _], _, [tx, ty, _, _]]) = *modelview;
            [tx + ax * x + bx * y, ty + ay * x + by * y, depth, w]
        } else {
            modelview.apply(position)
        };
    }

    /// 円錐の向きを、逆行列の転置 `inverse` で目の座標にして覚える。
    ///
    /// # 契約
    /// - 後: 渡された光の位置を通り `direction` に垂直な面の式を目の座標にした、始めの三つの係数 @test(spot_directions_turn_with_the_inverse) @test(sake::guests glcalc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [f32; 3], &Matrix))]
    pub fn aim(&mut self, direction: [f32; 3], inverse: &Matrix) {
        let ([x, y, z], [a, b, c]) = (direction, self.given);
        let [x, y, z, _] = inverse.apply([x, y, z, -(x * a + y * b + z * c)]);
        self.direction = [x, y, z];
    }

    /// 互換パックのスポットの向き (平行移動を除いて行列を掛ける)。
    ///
    /// # 契約
    /// - 後: 向きが行列の左上の 3x3 を掛けたもの @test(pack_spot_directions_ignore_the_translation)
    pub(crate) const fn aim_by_pack(&mut self, [x, y, z]: [f32; 3], modelview: &Matrix) {
        let Matrix([[a0, a1, a2, _], [b0, b1, b2, _], [c0, c1, c2, _], _]) = *modelview;
        // 3 つの積だけを足す (4 つ目の +0 を足すと -0 が消える)。
        self.direction = [a0 * x + b0 * y + c0 * z, a1 * x + b1 * y + c1 * z, a2 * x + b2 * y + c2 * z];
    }
}

/// GL_LIGHT0。
const LIGHT0: u32 = 0x4000;

/// 光の計算の状態 (GL_LIGHTING_BIT の、面の中の色の他)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Lighting {
    /// 場面の環境光。
    pub scene: Glow,
    /// 目の位置を使って鏡面光を計算するか。
    pub local_viewer: bool,
    /// 裏の面を裏の材質で照らすか。
    pub two_sided: bool,
    /// 表と裏の材質。
    pub materials: [Material; 2],
    /// 今の色が追う面と色 (glColorMaterial)。
    pub tracking: (Face, Tracked),
    /// 光。
    pub lights: [Light; LIGHTS],
}

impl Lighting {
    /// 初めの状態。
    ///
    /// # 契約
    /// - 後: 仕様の表 6.8・6.9 の初めの値。場面の環境光の 0.2 は、成分の倍率を一度往復させてから覚える @test(lights_start_as_the_specification_says)
    #[must_use]
    pub fn new(format: Format) -> Lighting {
        let scales = Scales::new(format);
        let other = Light::start(false);
        Lighting {
            scene: Glow(scales.round_trip([0.2, 0.2, 0.2, 1.0])),
            local_viewer: false,
            two_sided: false,
            materials: [Material::START; 2],
            tracking: (Face::FrontAndBack, Tracked::AmbientAndDiffuse),
            lights: [Light::start(true), other, other, other, other, other, other, other],
        }
    }

    /// 光の名前 `word` (GL_LIGHT0 から) の、番号と今の値。
    ///
    /// # 契約
    /// - 拒む: 光でない語は `None` @test(lights_start_as_the_specification_says)
    /// - 後: [`Lighting::lights`] の番号と、その光 @test(lights_start_as_the_specification_says)
    #[must_use]
    pub fn numbered(&self, word: u32) -> Option<(usize, Light)> {
        let index = usize::try_from(word.checked_sub(LIGHT0)?).ok()?;
        Some((index, *self.lights.get(index)?))
    }

    /// 今の色 `color` を、追う材質の色に写す (GL_COLOR_MATERIAL が入っているとき、色か追う面を変えるたびに)。
    ///
    /// # 契約
    /// - 後: glColorMaterial の面の追う色だけが `color` になる @test(tracked_colors_ignore_material_calls)
    #[flux_rs::spec(fn(&mut Self, [f32; 4]))]
    pub fn track(&mut self, color: [f32; 4]) {
        let (face, tracked) = self.tracking;
        self.materials = by_side(self.materials, |side, mut material| {
            for which in MaterialColor::ALL.into_iter().filter(|which| face.covers(side) && tracked.covers(*which)) {
                material.paint(which, color);
            }
            material
        });
    }

    /// 材質を変える (glMaterial)。`tracking` は GL_COLOR_MATERIAL が入っているか。
    ///
    /// # 契約
    /// - 後: `face` の材質の値。今の色が追っている色は変えない @test(tracked_colors_ignore_material_calls)
    pub(crate) fn set_material(&mut self, face: Face, value: MaterialValue, tracking: bool) {
        let (tracked_face, tracked) = self.tracking;
        self.materials = by_side(self.materials, |side, mut material| {
            if face.covers(side) {
                let held = tracking && tracked_face.covers(side);
                match value {
                    MaterialValue::Color(colors, color) => {
                        for which in MaterialColor::ALL.into_iter().filter(|which| colors.covers(*which) && !(held && tracked.covers(*which))) {
                            material.paint(which, color);
                        }
                    }
                    MaterialValue::Shininess(shininess) => material.shininess = shininess,
                    MaterialValue::Indexes(indexes) => material.indexes = indexes,
                }
            }
            material
        });
    }
}

/// 表と裏の材質を `change` で一つずつ変えた組。
///
/// # 契約
/// - 後: 表は `change` に表の面を、裏は裏の面を渡した答え @test(tracked_colors_ignore_material_calls)
fn by_side<F: Fn(Face, Material) -> Material>([front, back]: [Material; 2], change: F) -> [Material; 2] {
    [change(Face::Front, front), change(Face::Back, back)]
}

#[cfg(test)]
mod tests;
