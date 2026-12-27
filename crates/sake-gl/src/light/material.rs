//! 材質の色と光沢。

use super::*;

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
    pub(super) const fn covers(self, color: MaterialColor) -> bool {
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
    pub(super) const ALL: [MaterialColor; 4] = [MaterialColor::Ambient, MaterialColor::Diffuse, MaterialColor::Specular, MaterialColor::Emission];
}

/// 鏡面の鋭さ (0 から 128)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(transparent)]
pub struct Shininess(f32);

impl Shininess {
    /// 初めの鋭さ。
    pub(super) const START: Shininess = Shininess(0.0);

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
    #[flux_rs::spec(fn(&mut Self, MaterialColor, [f32; 4]))]
    pub(super) const fn paint(&mut self, which: MaterialColor, color: [f32; 4]) {
        match which {
            MaterialColor::Ambient => self.ambient = color,
            MaterialColor::Diffuse => self.diffuse = color,
            MaterialColor::Specular => self.specular = color,
            MaterialColor::Emission => self.emission = Glow(color),
        }
    }
}
