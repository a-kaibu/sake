//! 頂点属性の場所の関数 (glBindAttribLocation と glGetAttribLocation)。どちらも表示リストに取っておけない。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::{Glsl, MOST_SOURCE};
use crate::error::GlError;

/// `glBindAttribLocation(program, index, name)`。
///
/// # 契約
/// - 拒む: 番号が最大以上は GL_INVALID_VALUE、`gl_` で始まる名前は GL_INVALID_OPERATION
/// - 後: 次のリンクからその場所 @test(sake::guests gl2attrib::the_default_host_matches_windows)
pub fn bind_attribute(mut state: Glsl<'_>, (GlEnum(program), GlEnum(index), name): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let name = state.guest.c_string(name, MOST_SOURCE)?;
    state.answer(|_, shaders| shaders.bind_attribute(program, index, name.as_deref().ok_or(GlError::InvalidValue)?).map(|()| 0))
}

/// `glGetAttribLocation(program, name)`。
///
/// # 契約
/// - 後: 属性の場所。できなければ -1 @test(sake::guests gl2attrib::the_default_host_matches_windows)
pub fn attribute_location(mut state: Glsl<'_>, (GlEnum(program), name): (GlEnum, Va)) -> Result<Answer, Halt> {
    let name = state.guest.c_string(name, MOST_SOURCE)?;
    let found = state.act(|_, shaders| shaders.attribute_location(program, name.as_deref().ok_or(GlError::InvalidValue)?));
    Ok(Answer::new(found.flatten().absent(Absent::NotFound, u32::MAX)))
}
