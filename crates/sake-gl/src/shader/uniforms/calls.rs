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

/// 引数で渡した整数の組を置く。
fn put_integers(mut state: View<'_>, location: i32, values: &[i32]) -> Result<Answer, Halt> {
    let words = values.iter().map(|value| value.cast_unsigned()).collect();
    state.put_uniform(Put { location, shape: Shape::Integers(values.len()), count: 1, words });
    Ok(Answer::new(0))
}

/// `glUniform1i(location, v0)`。整数と真偽の一様変数と `sampler2D` に置ける。
///
/// # Errors
///
/// 無い。
pub fn uniform_integer(state: View<'_>, (GlInt(location), GlInt(one)): (GlInt, GlInt)) -> Result<Answer, Halt> {
    put_integers(state, location, &[one])
}

/// `glUniform2i(location, v0, v1)`。
///
/// # Errors
///
/// 無い。
pub fn uniform_integer_pair(state: View<'_>, (GlInt(location), GlInt(one), GlInt(two)): (GlInt, GlInt, GlInt)) -> Result<Answer, Halt> {
    put_integers(state, location, &[one, two])
}

/// `glUniform3i(location, v0, v1, v2)`。
///
/// # Errors
///
/// 無い。
pub fn uniform_integer_triple(state: View<'_>, (GlInt(location), GlInt(one), GlInt(two), GlInt(three)): (GlInt, GlInt, GlInt, GlInt)) -> Result<Answer, Halt> {
    put_integers(state, location, &[one, two, three])
}

/// `glUniform4i(location, v0, v1, v2, v3)`。
///
/// # Errors
///
/// 無い。
pub fn uniform_integer_quad(state: View<'_>, (GlInt(location), GlInt(one), GlInt(two), GlInt(three), GlInt(four)): (GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Answer, Halt> {
    put_integers(state, location, &[one, two, three, four])
}

/// `glUniform{1,2,3,4}iv(location, count, value)`。小数の一様変数には置けない。
///
/// # Errors
///
/// 読めない番地がある。
pub fn uniform_integers<const N: usize>(state: View<'_>, (GlInt(location), GlInt(count), from): (GlInt, GlInt, Va)) -> Result<Answer, Halt> {
    put_from(state, Put { location, shape: Shape::Integers(N), count, words: Vec::new() }, from)
}

/// `glUniformMatrix{2,3,4}fv`・`glUniformMatrix{2x3,...}fv` の `(location, count, transpose, value)`。`transpose` は下のバイトだけを見る。
///
/// # Errors
///
/// 読めない番地がある。
pub fn uniform_matrix<const COLUMNS: u8, const ROWS: u8>(state: View<'_>, (GlInt(location), GlInt(count), GlEnum(transpose), from): (GlInt, GlInt, GlEnum, Va)) -> Result<Answer, Halt> {
    let by_rows = transpose & 0xff != 0;
    put_from(state, Put { location, shape: Shape::Matrix { columns: COLUMNS, rows: ROWS, by_rows }, count, words: Vec::new() }, from)
}
