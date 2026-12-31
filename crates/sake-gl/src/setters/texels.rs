//! テクスチャの値を一つ置く関数 (glTexEnv・glTexGen・glTexParameter) と、使うテクスチャを替える関数。

use sake_winapi::args::{GlEnum, GlInt, SingleBits};
use sake_winapi::portable::DoubleBits;
use sake_winapi::step::{Answer, Halt};

use super::{double, set, single};
use crate::command::layout::Shape;
use crate::command::{Command, Given};
use crate::component::Component;
use crate::view::View;

/// 一つの数 `value` で渡した、並びが `shape` の値 (色の成分は倍率を掛ける)。
fn one<T: Component>(shape: Shape, value: T) -> Given {
    Given::One(shape.number(value))
}

/// `glTexEnvf(target, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_env_single(state: View<'_>, (GlEnum(target), GlEnum(name), value): (GlEnum, GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::TexEnv(target, name, one(Shape::of_env(name), single(value))))
}

/// `glTexEnvi(target, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_env_integer(state: View<'_>, (GlEnum(target), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::TexEnv(target, name, one(Shape::of_env(name), value)))
}

/// `glTexGend(coord, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_gen_double(state: View<'_>, (GlEnum(axis), GlEnum(name), value): (GlEnum, GlEnum, DoubleBits)) -> Result<Answer, Halt> {
    set(state, Command::TexGen(axis, name, one(Shape::of_gen(name), double(value))))
}

/// `glTexGenf(coord, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_gen_single(state: View<'_>, (GlEnum(axis), GlEnum(name), value): (GlEnum, GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::TexGen(axis, name, one(Shape::of_gen(name), single(value))))
}

/// `glTexGeni(coord, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_gen_integer(state: View<'_>, (GlEnum(axis), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::TexGen(axis, name, one(Shape::of_gen(name), value)))
}

/// `glTexParameterf(target, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_parameter_single(state: View<'_>, (GlEnum(target), GlEnum(name), value): (GlEnum, GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::TexParameter(target, name, one(Shape::of_texture(name), single(value))))
}

/// `glTexParameteri(target, pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn tex_parameter_integer(state: View<'_>, (GlEnum(target), GlEnum(name), GlInt(value)): (GlEnum, GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::TexParameter(target, name, one(Shape::of_texture(name), value)))
}

/// `glBindTexture(target, texture)`。
///
/// # Errors
///
/// 無い。
pub fn bind_texture(state: View<'_>, (GlEnum(target), GlEnum(name)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::BindTexture(target, name))
}
