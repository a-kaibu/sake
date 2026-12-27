//! 一様変数の場所の関数 (glGetUniformLocation)。値を置く呼び出しは表示リストに取っておけるので、[`crate::order::Order`] で行う。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::{Glsl, MOST_SOURCE};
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
