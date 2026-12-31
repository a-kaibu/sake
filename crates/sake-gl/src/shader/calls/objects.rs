//! ARB_shader_objects の関数のうち、シェーダーとプログラムを一つの「もの」として扱うもの (guest/gl2later.golden)。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Glsl;
use super::query::{Told, empty_log, program_value, shader_value};
use crate::error::GlError;
use crate::shader::Shaders;

/// GL_OBJECT_TYPE_ARB。
const OBJECT_TYPE: u32 = 0x8b4e;
/// GL_SHADER_OBJECT_ARB。
const SHADER_OBJECT: u32 = 0x8b48;
/// GL_PROGRAM_OBJECT_ARB。
const PROGRAM_OBJECT: u32 = 0x8b40;

/// 名前 `name` のシェーダーかプログラムを消す。無い名前は GL_INVALID_VALUE。
fn dropped(shaders: &mut Shaders, name: u32) -> Result<(), GlError> {
    if shaders.is_program(name) {
        shaders.delete_program(name)
    } else if name != 0 && !shaders.is_shader(name) {
        Err(GlError::InvalidValue)
    } else {
        shaders.delete_shader(name)
    }
}

/// `glDeleteObjectARB(obj)`。
///
/// # 契約
/// - 後: シェーダーもプログラムも消す。0 は何もしない @test(sake::guests gl2later::the_default_host_matches_windows)
pub fn delete_object(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| dropped(shaders, name).map(|()| 0))
}

/// `glGetObjectParameterivARB(obj, pname, params)`。
///
/// # 契約
/// - 後: ものの種類か、その種類の問い合わせの値を書く。無い名前は GL_INVALID_VALUE @test(sake::guests gl2later::the_default_host_matches_windows)
pub fn object_parameter(mut state: Glsl<'_>, (GlEnum(name), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|_, shaders| {
        if shaders.is_program(name) {
            if pname == OBJECT_TYPE { Ok(Told::Value(PROGRAM_OBJECT)) } else { program_value(shaders, name, pname) }
        } else if shaders.is_shader(name) {
            if pname == OBJECT_TYPE { Ok(Told::Value(SHADER_OBJECT)) } else { shader_value(shaders, name, pname).map(Told::Value) }
        } else {
            Err(GlError::InvalidValue)
        }
    });
    state.write_value(value, out)
}

/// `glGetInfoLogARB(obj, maxLength, length, infoLog)`。
///
/// # 契約
/// - 後: 空の文字列を写す。無い名前は GL_INVALID_OPERATION @test(sake::guests gl2later::the_default_host_matches_windows)
pub fn info_log(state: Glsl<'_>, (GlEnum(name), GlInt(size), length, out): (GlEnum, GlInt, Va, Va)) -> Result<Answer, Halt> {
    empty_log(state, size, length, out, |shaders| if shaders.is_shader(name) || shaders.is_program(name) { Ok(()) } else { Err(GlError::InvalidOperation) })
}

/// `glGetHandleARB(pname)`。
///
/// # 契約
/// - 後: GL_PROGRAM_OBJECT_ARB は使っているプログラムの名前。他の名前は GL_INVALID_ENUM @test(sake::guests gl2later::the_default_host_matches_windows)
pub fn get_handle(mut state: Glsl<'_>, (GlEnum(word),): (GlEnum,)) -> Result<Answer, Halt> {
    let current = state.current.as_ref().map(|(context, _)| context.program);
    let handle = state.act(|_, _| match word {
        PROGRAM_OBJECT => current.ok_or(GlError::InvalidOperation),
        _ => Err(GlError::InvalidEnum),
    });
    Ok(Answer::new(handle.absent(Absent::Declined, 0)))
}
