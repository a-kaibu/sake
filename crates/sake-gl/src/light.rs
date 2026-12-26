//! 光と材質の状態 (glLight・glLightModel・glMaterial・glColorMaterial、kikizake の opengl の light-*、Windows 実機)。

use sake_save::Save;
use crate::error::GlError;
use crate::format::{Format, Kind};
use crate::matrix::Matrix;
use crate::names::{Face, gl_enum};

/// 光の数 (GL_MAX_LIGHTS)。
pub const LIGHTS: usize = 8;

/// 色の成分の倍率: 形式の成分の最も大きい値。無いアルファは 8 ビットとして扱う。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scales([f32; 4]);

impl Scales {
    /// 色の番号の形式の倍率。
    pub const ONE: Scales = Scales([1.0; 4]);

    /// 成分が 8 ビットずつの形式の倍率。
    #[cfg(test)]
    pub(crate) const EIGHT: Scales = Scales([255.0; 4]);

    /// 形式 `format` の倍率。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファの `2^ビット数 - 1`。色の番号の形式は 1 @test(emission_is_kept_in_the_channels_scale) @test(sake::guests glcalc::the_default_host_matches_windows)
    #[must_use]
    pub fn new(format: Format) -> Scales {
        if matches!(format.kind, Kind::Index) {
            return Scales::ONE;
        }
        let [(red, _), (green, _), (blue, _)] = format.channels();
        let alpha = if format.alpha_bits() == 0 { 8 } else { format.alpha_bits() };
        Scales([red, green, blue, alpha].map(|bits| f32::from(u8::MAX.unbounded_shr(u8::BITS.saturating_sub(u32::from(bits))))))
    }

    /// 成分ごとの倍率。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファの倍率 @test(emission_is_kept_in_the_channels_scale)
    ///
    /// 篩型で絞らない: 形式が決める
    #[must_use]
    pub const fn get(self) -> [f32; 4] {
        self.0
    }

    /// 形式 `format` の、描く画素の色の倍率。
    ///
    /// # 契約
    /// - 後: [`Scales::new`] と同じで、無いアルファだけは赤と同じ @test(emission_is_kept_in_the_channels_scale)
    #[must_use]
    pub fn drawn(format: Format) -> Scales {
        let Scales([red, green, blue, alpha]) = Scales::new(format);
        Scales([red, green, blue, if format.alpha_bits() == 0 { red } else { alpha }])
    }

    /// 色を成分の倍率に掛け、逆数を掛けて戻した値 (光の色・場面の環境光・放射・霧の色はこの形で覚える)。
    ///
    /// # 契約
    /// - 後: 成分ごとの `(v * 倍率) * (1 / 倍率)` @test(emission_is_kept_in_the_channels_scale)
    ///
    /// 篩型で絞らない: ゲストの渡すどの色でも
    #[must_use]
    pub(crate) fn round_trip(self, color: [f32; 4]) -> [f32; 4] {
        let Scales([a, b, c, d]) = self;
        let [red, green, blue, alpha] = color;
        let one = |value: f32, scale: f32| (value * scale) * scale.recip();
        [one(red, a), one(green, b), one(blue, c), one(alpha, d)]
    }
}

/// 成分の倍率を掛けて使う色。Windows は倍率を掛けた値だけを覚えるので、読む値は計算に使う値と違う。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(transparent)]
pub struct Glow([f32; 4]);

impl Glow {
    /// 渡された色 `color`。
    ///
    /// # 契約
    /// - 後: [`Glow::scaled`] は `color` の倍 @test(emission_is_kept_in_the_channels_scale)
    ///
    /// 篩型で絞らない: ゲストの渡すどの色でも
    #[must_use]
    pub const fn new(color: [f32; 4]) -> Glow {
        Glow(color)
    }

    /// 倍率 `scales` を掛けた、計算に使う色。
    ///
    /// # 契約
    /// - 後: 成分ごとの積 @test(emission_is_kept_in_the_channels_scale)
    ///
    /// 篩型で絞らない: どの倍率でも
    #[must_use]
    pub const fn scaled(self, scales: Scales) -> [f32; 4] {
        let (Glow([red, green, blue, alpha]), Scales([a, b, c, d])) = (self, scales);
        [red * a, green * b, blue * c, alpha * d]
    }

    /// glGet で読める色。
    ///
    /// # 契約
    /// - 後: 倍率を往復させた色 @test(emission_is_kept_in_the_channels_scale)
    ///
    /// 篩型で絞らない: どの倍率でも
    #[must_use]
    pub fn shown(self, scales: Scales) -> [f32; 4] {
        scales.round_trip(self.0)
    }
}

gl_enum! {
    /// 材質の色のうち、今の色が追うもの (glColorMaterial)。
    Tracked {
        /// 環境光。
        Ambient = 0x1200,
        /// 拡散光。
        Diffuse = 0x1201,
        /// 鏡面光。
        Specular = 0x1202,
        /// 放射。
        Emission = 0x1600,
        /// 環境光と拡散光。
        AmbientAndDiffuse = 0x1602,
    }
}

impl Tracked {
    /// 色 `color` を含むか。
    ///
    /// # 契約
    /// - 後: 同じ色か、環境光と拡散光の組がその一つを含む @test(tracked_colors_ignore_material_calls)
    const fn covers(self, color: MaterialColor) -> bool {
        match self {
            Tracked::Ambient => matches!(color, MaterialColor::Ambient),
            Tracked::Diffuse => matches!(color, MaterialColor::Diffuse),
            Tracked::Specular => matches!(color, MaterialColor::Specular),
            Tracked::Emission => matches!(color, MaterialColor::Emission),
            Tracked::AmbientAndDiffuse => matches!(color, MaterialColor::Ambient | MaterialColor::Diffuse),
        }
    }
}

/// 材質の四つの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialColor {
    /// 環境光。
    Ambient,
    /// 拡散光。
    Diffuse,
    /// 鏡面光。
    Specular,
    /// 放射。
    Emission,
}

impl MaterialColor {
    /// 四つの色の全て。
    const ALL: [MaterialColor; 4] = [MaterialColor::Ambient, MaterialColor::Diffuse, MaterialColor::Specular, MaterialColor::Emission];
}

/// 鏡面の鋭さ (0 から 128)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(transparent)]
pub struct Shininess(f32);

impl Shininess {
    /// 初めの鋭さ。
    const START: Shininess = Shininess(0.0);

    /// 鋭さ `value`。
    ///
    /// # 契約
    /// - 拒む: 0 から 128 でなければ [`GlError::InvalidValue`] @test(shininess_has_a_range)
    /// - 後: 渡された値 @test(shininess_has_a_range)
    pub fn new(value: f32) -> Result<Shininess, GlError> {
        if (0.0..=128.0).contains(&value) { Ok(Shininess(value)) } else { Err(GlError::InvalidValue) }
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 0 から 128 @test(shininess_has_a_range)
    #[must_use]
    pub const fn get(self) -> f32 {
        self.0
    }
}

/// glMaterial の引数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MaterialValue {
    /// 色 (一つか、環境光と拡散光)。
    Color(Tracked, [f32; 4]),
    /// 鏡面の鋭さ。
    Shininess(Shininess),
    /// 色の番号 (環境光・拡散光・鏡面光)。
    Indexes([f32; 3]),
}

/// 一つの面の材質。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Material {
    /// 環境光。
    #[save(1)]
    pub ambient: [f32; 4],
    /// 拡散光。
    #[save(2)]
    pub diffuse: [f32; 4],
    /// 鏡面光。
    #[save(3)]
    pub specular: [f32; 4],
    /// 放射。
    #[save(4)]
    pub emission: Glow,
    /// 鏡面の鋭さ。
    #[save(5)]
    pub shininess: Shininess,
    /// 色の番号。
    #[save(6)]
    pub indexes: [f32; 3],
}

impl Material {
    /// 初めの材質 (仕様の表 6.8)。
    pub const START: Material = Material {
        ambient: [0.2, 0.2, 0.2, 1.0],
        diffuse: [0.8, 0.8, 0.8, 1.0],
        specular: [0.0, 0.0, 0.0, 1.0],
        emission: Glow([0.0, 0.0, 0.0, 1.0]),
        shininess: Shininess::START,
        indexes: [0.0, 1.0, 1.0],
    };

    /// 色 `which` の値。
    ///
    /// # 契約
    /// - 後: glGetMaterial で読める色。放射だけは倍率 `scales` を往復させた値 @test(emission_is_kept_in_the_channels_scale)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[must_use]
    pub fn color(&self, which: MaterialColor, scales: Scales) -> [f32; 4] {
        match which {
            MaterialColor::Ambient => self.ambient,
            MaterialColor::Diffuse => self.diffuse,
            MaterialColor::Specular => self.specular,
            MaterialColor::Emission => self.emission.shown(scales),
        }
    }

    /// 色 `which` を `color` にする。
    ///
    /// # 契約
    /// - 後: その色だけが変わる @test(tracked_colors_ignore_material_calls)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの色でも
    #[flux_rs::spec(fn(&mut Self, MaterialColor, [f32; 4]))]
    const fn paint(&mut self, which: MaterialColor, color: [f32; 4]) {
        match which {
            MaterialColor::Ambient => self.ambient = color,
            MaterialColor::Diffuse => self.diffuse = color,
            MaterialColor::Specular => self.specular = color,
            MaterialColor::Emission => self.emission = Glow(color),
        }
    }
}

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
    #[save(1)]
    pub ambient: Glow,
    /// 拡散光。
    #[save(2)]
    pub diffuse: Glow,
    /// 鏡面光。
    #[save(3)]
    pub specular: Glow,
    /// 目の座標の位置。
    #[save(4)]
    pub position: [f32; 4],
    /// 渡されたままの位置 (w を除く)。
    #[save(5)]
    given: [f32; 3],
    /// 目の座標の円錐の向き。
    #[save(6)]
    pub direction: [f32; 3],
    /// 鋭さ。
    #[save(7)]
    pub exponent: f32,
    /// 円錐の角度。
    #[save(8)]
    pub cutoff: f32,
    /// 距離の 0 次・1 次・2 次の弱まり。
    #[save(9)]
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
    /// - 変える: self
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの位置でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの向きでも
    #[flux_rs::spec(fn(&mut Self, [f32; 3], &Matrix))]
    pub fn aim(&mut self, direction: [f32; 3], inverse: &Matrix) {
        let ([x, y, z], [a, b, c]) = (direction, self.given);
        let [x, y, z, _] = inverse.apply([x, y, z, -(x * a + y * b + z * c)]);
        self.direction = [x, y, z];
    }
}

/// GL_LIGHT0。
const LIGHT0: u32 = 0x4000;

/// 光の計算の状態 (GL_LIGHTING_BIT の、面の中の色の他)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Lighting {
    /// 場面の環境光。
    #[save(1)]
    pub scene: Glow,
    /// 目の位置を使って鏡面光を計算するか。
    #[save(2)]
    pub local_viewer: bool,
    /// 裏の面を裏の材質で照らすか。
    #[save(3)]
    pub two_sided: bool,
    /// 表と裏の材質。
    #[save(4)]
    pub materials: [Material; 2],
    /// 今の色が追う面と色 (glColorMaterial)。
    #[save(5)]
    pub tracking: (Face, Tracked),
    /// 光。
    #[save(6)]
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの語でも (光でない語は拒む)
    #[must_use]
    pub fn numbered(&self, word: u32) -> Option<(usize, Light)> {
        let index = usize::try_from(word.checked_sub(LIGHT0)?).ok()?;
        Some((index, *self.lights.get(index)?))
    }

    /// 今の色 `color` を、追う材質の色に写す (GL_COLOR_MATERIAL が入っているとき、色か追う面を変えるたびに)。
    ///
    /// # 契約
    /// - 後: glColorMaterial の面の追う色だけが `color` になる @test(tracked_colors_ignore_material_calls)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの色でも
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
    /// - 変える: self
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
///
/// 篩型で絞らない: どの材質でも (渡して答えを並べるだけ)
fn by_side<F: Fn(Face, Material) -> Material>([front, back]: [Material; 2], change: F) -> [Material; 2] {
    [change(Face::Front, front), change(Face::Back, back)]
}

#[cfg(test)]
mod tests;
