//! glUseProgram と glUniform。表示リストに取っておけるので、引数を呼び出しにして渡す。今の文脈が無くても、番地の先は読む。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::{Put, Shape};
use crate::memory::Batch;
use crate::view::View;

#[cfg(test)]
mod tests;

/// `glUseProgram(program)`。
///
/// # Errors
///
/// 無い。
pub fn use_program(mut state: View<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.use_program(name);
    Ok(Answer::new(0))
}

/// 番地 `from` の値の組を置く。読むのは置く先があるときだけ。
fn put_from(mut state: View<'_>, mut put: Put, from: Va) -> Result<Answer, Halt> {
    let count = put.needed();
    if count != 0 {
        put.words = state.words(from, Batch { start: 0, count })?;
    }
    state.put_uniform(put);
    Ok(Answer::new(0))
}

/// `glUniform{1,2,3,4}fv(location, count, value)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn uniform_floats<const N: usize>(state: View<'_>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Answer, Halt> {
    put_from(state, Put { location, shape: Shape::Floats(N), count, words: Vec::new() }, from)
}

/// `glUniform1i(location, v0)`。`sampler2D` の一様変数にだけ置ける。
///
/// # Errors
///
/// 無い。
pub fn uniform_integer(mut state: View<'_>, (GlInt(location), GlInt(value)): (GlInt, GlInt)) -> Result<Answer, Halt> {
    state.put_uniform(Put { location, shape: Shape::Integers, count: 1, words: vec![value.cast_unsigned()] });
    Ok(Answer::new(0))
}

/// `glUniform1iv(location, count, value)`。小数の一様変数には置けない。
///
/// # Errors
///
/// 読めない番地がある。
pub fn uniform_integers(state: View<'_>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Answer, Halt> {
    put_from(state, Put { location, shape: Shape::Integers, count, words: Vec::new() }, from)
}

/// `glUniformMatrix{2,3,4}fv(location, count, transpose, value)`。`transpose` は下のバイトだけを見る。
///
/// # Errors
///
/// 読めない番地がある。
pub fn uniform_matrix<const ORDER: u8>(state: View<'_>, (GlInt(location), GlInt(count), GlEnum(transpose), from): (GlInt, GlInt, GlEnum, Va)) -> Result<Answer, Halt> {
    let rows = transpose & 0xff != 0;
    put_from(state, Put { location, shape: Shape::Matrix { order: ORDER, rows }, count, words: Vec::new() }, from)
}
