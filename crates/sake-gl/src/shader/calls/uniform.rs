//! 一様変数の場所と値の問い合わせ。値を置く呼び出しは表示リストに取っておけるので、[`crate::order::Order`] で行う。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::{Glsl, MOST_SOURCE};
use crate::query::calls::Written;
use crate::error::GlError;

/// `glGetUniformLocation(program, name)`。
///
/// # 契約
/// - 後: [`Shaders`](crate::shader::Shaders) の場所。できなければ -1 @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub fn uniform_location(mut state: Glsl<'_>, (GlEnum(program), name): (GlEnum, Va)) -> Result<Answer, Halt> {
    let name = state.guest.c_string(name, MOST_SOURCE)?;
    let found = state.act(|_, shaders| shaders.uniform_location(program, name.as_deref().ok_or(GlError::InvalidValue)?));
    Ok(Answer::new(found.absent(Absent::Windows("gl2uniform"), -1).cast_unsigned()))
}

/// `glGetUniform{f,i}v(program, location, params)`。
///
/// # 契約
/// - 拒む: 無いプログラムは GL_INVALID_VALUE、シェーダー・リンクできていないプログラム・知らない場所は GL_INVALID_OPERATION。何も書かない
/// - 後: 場所の要素の成分を型 `T` で書く。行列は列の順 @test(sake::guests gl2uniformget::the_default_host_matches_windows)
pub fn get_uniform<T: Written>(mut state: Glsl<'_>, (GlEnum(program), GlInt(location), out): (GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    let held = state.act(|_, shaders| shaders.uniform_value(program, location));
    if let Some(held) = held {
        let bytes: Vec<u8> = held.into_iter().flat_map(T::written).collect();
        state.guest.write(out, &bytes)?;
    }
    Ok(Answer::new(0))
}
