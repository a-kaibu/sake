//! 値を番地の先の並びで渡す、状態を変える関数。読む数の個数は名前で決まる ([`Shape`])。

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::layout::Shape;
use super::{Command, Given};
use crate::component::Stored;
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

mod attribute;
pub use attribute::{vertex_attrib, vertex_attrib_scaled};
mod plain;
pub use plain::{blend_func, clip_plane, multi_tex_coord};
#[cfg(test)]
mod tests;

/// 番地 `at` の、形 `shape` の型 `T` の数を読み、`command` の作る呼び出しを行う。文脈が無ければ何も読まない。
fn vector<T: Stored>(mut state: View<'_>, shape: Shape, at: Va, command: impl FnOnce(Given) -> Command) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let count = match shape {
        Shape::Unknown => 0,
        Shape::One | Shape::Part => 1,
        Shape::Three => 3,
        Shape::Four | Shape::Color => 4,
    };
    let bytes = state.guest.read_vec(at, index(Places { start: at.get(), stride: T::SIZE }.length(count)))?;
    let mut values = [0.0; 4];
    for (to, from) in values.iter_mut().zip(T::list(&bytes)) {
        *to = shape.number(from);
    }
    state.set(command(Given::Many(values)));
    Ok(Answer::new(0))
}

/// `glFog{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn fog<T: Stored>(state: View<'_>, (GlEnum(name), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_fog(name), at, |given| Command::Fog(name, given))
}

/// `glLightModel{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn light_model<T: Stored>(state: View<'_>, (GlEnum(name), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_scene(name), at, |given| Command::LightModel(name, given))
}

/// `glLight{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn light<T: Stored>(state: View<'_>, (GlEnum(light), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_light(name), at, |given| Command::Light(light, name, given))
}

/// `glMaterial{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn material<T: Stored>(state: View<'_>, (GlEnum(face), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_material(name), at, |given| Command::Material(face, name, given))
}

/// `glTexEnv{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_env<T: Stored>(state: View<'_>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_env(name), at, |given| Command::TexEnv(target, name, given))
}

/// `glTexGen{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_gen<T: Stored>(state: View<'_>, (GlEnum(axis), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_gen(name), at, |given| Command::TexGen(axis, name, given))
}

/// `glTexParameter{f,i,d}v`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_parameter<T: Stored>(state: View<'_>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    vector::<T>(state, Shape::of_texture(name), at, |given| Command::TexParameter(target, name, given))
}
