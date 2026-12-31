//! 混ぜ方と、使うテクスチャの単位と、深さの消し方と、一様変数の小数を置く関数。

use sake_winapi::args::{GlEnum, GlInt, SingleBits};
use sake_winapi::step::{Answer, Halt};

use super::{set, single};
use crate::command::Command;
use crate::shader::uniforms::Put;
use crate::view::View;

/// `glActiveTexture(texture)`。
///
/// # Errors
///
/// 無い。
pub fn active_texture(state: View<'_>, (GlEnum(unit),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::ActiveTexture(unit))
}

/// `glBlendColor(red, green, blue, alpha)`。
///
/// # Errors
///
/// 無い。
pub fn blend_color(state: View<'_>, (red, green, blue, alpha): (SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::BlendColor([red, green, blue, alpha].map(single)))
}

/// `glBlendEquation(mode)`。
///
/// # Errors
///
/// 無い。
pub fn blend_equation(state: View<'_>, (GlEnum(mode),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::BlendEquation(mode, mode))
}

/// `glBlendEquationSeparate(modeRGB, modeAlpha)`。
///
/// # Errors
///
/// 無い。
pub fn blend_equation_separate(state: View<'_>, (GlEnum(color), GlEnum(alpha)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::BlendEquation(color, alpha))
}

/// `glBlendFuncSeparate(sfactorRGB, dfactorRGB, sfactorAlpha, dfactorAlpha)`。
///
/// # Errors
///
/// 無い。
pub fn blend_func_separate(state: View<'_>, (GlEnum(source), GlEnum(dest), GlEnum(source_alpha), GlEnum(dest_alpha)): (GlEnum, GlEnum, GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::BlendFuncSeparate([source, dest, source_alpha, dest_alpha]))
}

/// `glClearDepthf(depth)`。
///
/// # Errors
///
/// 無い。
pub fn clear_depth_single(state: View<'_>, (depth,): (SingleBits,)) -> Result<Answer, Halt> {
    set(state, Command::ClearDepth(f64::from(single(depth))))
}

/// `values` を場所 `location` の一様変数に置く。
fn uniform<const N: usize>(mut state: View<'_>, location: i32, values: [f32; N]) -> Result<Answer, Halt> {
    state.put_uniform(Put::floats(location, values));
    Ok(Answer::new(0))
}

/// `glUniform1f(location, v0)`。
///
/// # Errors
///
/// 無い。
pub fn uniform1(state: View<'_>, (GlInt(location), x): (GlInt, SingleBits)) -> Result<Answer, Halt> {
    uniform(state, location, [single(x)])
}

/// `glUniform2f(location, v0, v1)`。
///
/// # Errors
///
/// 無い。
pub fn uniform2(state: View<'_>, (GlInt(location), x, y): (GlInt, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    uniform(state, location, [x, y].map(single))
}

/// `glUniform3f(location, v0, v1, v2)`。
///
/// # Errors
///
/// 無い。
pub fn uniform3(state: View<'_>, (GlInt(location), x, y, z): (GlInt, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    uniform(state, location, [x, y, z].map(single))
}

/// `glUniform4f(location, v0, v1, v2, v3)`。
///
/// # Errors
///
/// 無い。
pub fn uniform4(state: View<'_>, (GlInt(location), x, y, z, w): (GlInt, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    uniform(state, location, [x, y, z, w].map(single))
}
