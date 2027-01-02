//! ARB の組み立て言語のプログラム (ARB_vertex_program と ARB_fragment_program) の問い合わせ。GLSL のプログラムとは名前が別で、sake は
//! 作る関数の番地を返さないので、あるのは名前 0 のプログラムだけ。

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::Glsl;
use crate::cases::GlCase;
use crate::error::GlError;

/// GL_VERTEX_PROGRAM_ARB。
const VERTEX_PROGRAM: u32 = 0x8620;
/// GL_FRAGMENT_PROGRAM_ARB。
const FRAGMENT_PROGRAM: u32 = 0x8804;
/// GL_PROGRAM_LENGTH_ARB。
const PROGRAM_LENGTH: u32 = 0x8627;

/// `glIsProgramARB(program)`。組み立て言語のプログラムは無いので、いつも 0。
///
/// # 契約
/// - 後: GLSL のプログラムの名前でも 0 @test(sake::guests gl2callshader::the_default_host_matches_windows)
pub fn is_assembly_program(mut state: Glsl<'_>, (GlEnum(_),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, _| Ok(0))
}

/// `glGetProgramivARB(target, pname, params)`。
///
/// # 契約
/// - 拒む: 長さのほかの問い合わせは [`GlCase::AssemblyProgramQuery`]
/// - 後: 名前 0 のプログラムの長さ 0 を書く。知らない対象は GL_INVALID_ENUM @test(sake::guests gl2callshader::the_default_host_matches_windows)
pub fn get_assembly_program(mut state: Glsl<'_>, (GlEnum(target), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let Some(()) = state.act(|_, _| if matches!(target, VERTEX_PROGRAM | FRAGMENT_PROGRAM) { Ok(()) } else { Err(GlError::InvalidEnum) }) else {
        return Ok(Answer::new(0));
    };
    if pname != PROGRAM_LENGTH {
        return Err(Halt::Refused(GlCase::AssemblyProgramQuery.into()));
    }
    state.put(out, Some(0))
}
