//! 番地で渡す値の、名前ごとの並び (glLightfv など)。

use sake_num::{Absent, OrAbsent};
use super::{COLOR_INDEXES, FOG_COLOR, LOCAL_VIEWER, LightVector, SCENE_AMBIENT, SHININESS, TWO_SIDE};
use crate::component::Component;
use crate::fog::FogScalar;
use crate::light::{LightScalar, Tracked};
use crate::texture::blend::EnvName;
use crate::texture::coords::GenName;
use crate::texture::object::ParamName;

/// 名前ごとの、番地の先の数の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 名前を知らない (何も読まない)。
    Unknown,
    /// 一つの数。
    One,
    /// 色の一つの成分 (整数なら倍率を掛ける)。
    Part,
    /// 三つの数。
    Three,
    /// 四つの数。
    Four,
    /// 色の四つの成分 (整数なら倍率を掛ける)。
    Color,
}

impl Shape {
    /// glLight の名前の並び。
    ///
    /// # 契約
    /// - 後: 色は四つの成分、位置は四つ、向きは三つ、他の知っている名前は一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    #[must_use]
    pub fn of_light(name: u32) -> Shape {
        match LightVector::new(name) {
            Some(LightVector::Ambient | LightVector::Diffuse | LightVector::Specular) => Shape::Color,
            Some(LightVector::Position) => Shape::Four,
            Some(LightVector::SpotDirection) => Shape::Three,
            None => LightScalar::new(name).map(|_| Shape::One).absent(Absent::NotFound, Shape::Unknown),
        }
    }

    /// glMaterial の名前の並び。
    ///
    /// # 契約
    /// - 後: 色は四つの成分、色の番号は三つ、鋭さは一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    #[must_use]
    pub fn of_material(name: u32) -> Shape {
        match name {
            SHININESS => Shape::One,
            COLOR_INDEXES => Shape::Three,
            _ => Tracked::new(name).map(|_| Shape::Color).absent(Absent::NotFound, Shape::Unknown),
        }
    }

    /// glLightModel の名前の並び。
    ///
    /// # 契約
    /// - 後: 環境光は四つの成分、他の知っている名前は一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    #[must_use]
    pub const fn of_scene(name: u32) -> Shape {
        match name {
            LOCAL_VIEWER | TWO_SIDE => Shape::One,
            SCENE_AMBIENT => Shape::Color,
            _ => Shape::Unknown,
        }
    }

    /// glFog の名前の並び。
    ///
    /// # 契約
    /// - 後: 色は四つの成分、他の知っている名前は一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    #[must_use]
    pub fn of_fog(name: u32) -> Shape {
        match name {
            FOG_COLOR => Shape::Color,
            _ => FogScalar::new(name).map(|_| Shape::One).absent(Absent::NotFound, Shape::Unknown),
        }
    }

    /// glTexParameter の名前の並び。
    ///
    /// # 契約
    /// - 後: 縁の色は四つの成分、優先度は一つの成分、他の知っている名前は一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name) @test(sake::guests gltexname::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_texture(name: u32) -> Shape {
        match ParamName::new(name) {
            Some(ParamName::Border) => Shape::Color,
            Some(ParamName::Priority) => Shape::Part,
            Some(ParamName::Grow | ParamName::Shrink | ParamName::WrapS | ParamName::WrapT) => Shape::One,
            None => Shape::Unknown,
        }
    }

    /// glTexEnv の名前の並び。
    ///
    /// # 契約
    /// - 後: 色は四つの成分、合わせ方は一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    #[must_use]
    pub const fn of_env(name: u32) -> Shape {
        match EnvName::new(name) {
            Some(EnvName::Color) => Shape::Color,
            Some(EnvName::Mode) => Shape::One,
            None => Shape::Unknown,
        }
    }

    /// glTexGen の名前の並び。
    ///
    /// # 契約
    /// - 後: 面は四つ、作り方は一つ @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    #[must_use]
    pub const fn of_gen(name: u32) -> Shape {
        match GenName::new(name) {
            Some(GenName::Object | GenName::Eye) => Shape::Four,
            Some(GenName::Mode) => Shape::One,
            None => Shape::Unknown,
        }
    }

    /// この並びの数 `value`。
    ///
    /// # 契約
    /// - 後: 色の成分なら倍率を掛けた値、他はそのままの値 @test(sake-gl command::tests::vectors_have_the_length_of_their_name)
    pub fn number<T: Component>(self, value: T) -> f32 {
        match self {
            Shape::Color | Shape::Part => value.color(),
            Shape::Unknown | Shape::One | Shape::Three | Shape::Four => value.number(),
        }
    }
}
