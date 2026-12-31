//! 光・材質・霧の値を一つ置く関数。

use sake_winapi::args::{GlEnum, GlInt, SingleBits};
use sake_winapi::step::{Answer, Halt};

use super::{set, single};
use crate::command::{Command, Given};
use crate::component::Component;
use crate::view::View;

/// `glColorMaterial(face, mode)`。
///
/// # Errors
///
/// 無い。
pub fn color_material(state: View<'_>, (GlEnum(face), GlEnum(color)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::ColorMaterial(face, color))
}

/// `glFogf(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn fog_single(state: View<'_>, (GlEnum(name), value): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::Fog(name, Given::One(single(value))))
}

/// `glFogi(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn fog_integer(state: View<'_>, (GlEnum(name), GlInt(value)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::Fog(name, Given::One(value.number())))
}

/// `glLightModelf(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn light_model_single(state: View<'_>, (GlEnum(name), value): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::LightModel(name, Given::One(single(value))))
}

/// `glLightModeli(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn light_model_integer(state: View<'_>, (GlEnum(name), GlInt(value)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::LightModel(name, Given::One(value.number())))
}

/// `glLightf(light, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn light_single(state: View<'_>, (GlEnum(light), GlEnum(name), value): (GlEnum, GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::Light(light, name, Given::One(single(value))))
}

/// `glLighti(light, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn light_integer(state: View<'_>, (GlEnum(light), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::Light(light, name, Given::One(value.number())))
}

/// `glMaterialf(face, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn material_single(state: View<'_>, (GlEnum(face), GlEnum(name), value): (GlEnum, GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::Material(face, name, Given::One(single(value))))
}

/// `glMateriali(face, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn material_integer(state: View<'_>, (GlEnum(face), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::Material(face, name, Given::One(value.number())))
}
