//! シェーダーとプログラムの関数。誤りは文脈に残し、結果は 0。今の文脈が無ければ何もしない。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::portable::PointerList;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::{Compiled, Shaders};
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::shared::Shared;

#[cfg(test)]
mod tests;
mod active;
mod assembly;
mod attribute;
mod objects;
mod query;
mod uniform;

pub use query::{attached_shaders, get_program, get_shader, get_shader_source, program_log, shader_log};
pub use active::{active_attribute, active_uniform};
pub use assembly::{get_assembly_program, is_assembly_program};
pub use attribute::{attribute_location, bind_attribute};
pub use objects::{delete_object, get_handle, info_log, object_parameter};
pub use uniform::{get_uniform, uniform_location};

/// ソースと、その一つの文字列の長さの上限。
const MOST_SOURCE: usize = 1 << 20;

/// 関数の借りる状態。
pub struct Glsl<'a> {
    /// 今の文脈と、組で共にするもの。
    pub current: Option<(&'a mut Context, &'a mut Shared)>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl Glsl<'_> {
    /// glBegin と glEnd の外で `act` を行う。誤りは文脈に残して `None`。
    fn act<T>(&mut self, act: impl FnOnce(&mut Context, &mut Shaders) -> Result<T, GlError>) -> Option<T> {
        let (context, shared) = self.current.as_mut()?;
        let done = context.outside().and_then(|()| act(context, &mut shared.shaders));
        match done {
            Ok(done) => Some(done),
            Err(error) => {
                context.record(error);
                None
            }
        }
    }

    /// プログラム `program` の場所を尋ねる名前を読む。有効な一覧を決めきれないプログラムの場所は答えない。
    fn asked(&mut self, program: u32, name: Va) -> Result<Option<Vec<u8>>, Halt> {
        let name = self.guest.c_string(name, MOST_SOURCE)?;
        if self.act(|_, shaders| shaders.unsettled(program)) == Some(true) {
            return Err(Halt::Refused(GlCase::UnsettledActive.into()));
        }
        Ok(name)
    }

    /// 値を答える。できなければ 0。
    fn answer(&mut self, act: impl FnOnce(&mut Context, &mut Shaders) -> Result<u32, GlError>) -> Result<Answer, Halt> {
        Ok(Answer::new(self.act(act).absent(Absent::Declined, 0)))
    }

    /// 答えがあれば番地 `out` へ書く。
    fn put(&mut self, out: Va, value: Option<u32>) -> Result<Answer, Halt> {
        if let Some(value) = value
            && out != Va::new(0)
        {
            self.guest.write(out, &value.to_le_bytes())?;
        }
        Ok(Answer::new(0))
    }

    /// `count` 個の文字列を続けて読む。長さの並びが無いか、長さが負なら 0 で終わる。
    fn texts(&mut self, count: u32, texts: PointerList, lengths: Va) -> Result<Vec<u8>, Halt> {
        let mut source = Vec::new();
        for at in 0..count {
            let step = at.wrapping_mul(4);
            let text = Va::new(u32::from_le_bytes(self.guest.read::<4>(texts.slot(at))?));
            let length = if lengths == Va::new(0) {
                None
            } else {
                u32::try_from(i32::from_le_bytes(self.guest.read::<4>(Va::new(lengths.get().wrapping_add(step)))?)).ok()
            };
            match length {
                Some(length) => {
                    let mut piece = vec![0; crate::number::index(length).min(MOST_SOURCE)];
                    self.guest.read_into(text, &mut piece)?;
                    source.append(&mut piece);
                }
                None => source.extend(self.guest.c_string(text, MOST_SOURCE)?.absent(Absent::PastEnd, Vec::new())),
            }
            if source.len() > MOST_SOURCE {
                break;
            }
        }
        Ok(source)
    }

}

/// `glCreateShader(type)`。
///
/// # 契約
/// - 後: [`Shaders`] に作った名前 @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn create_shader(mut state: Glsl<'_>, (GlEnum(word),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| shaders.shader_made(word))
}

/// `glCreateProgram()`。
///
/// # 契約
/// - 後: [`Shaders`] に作った名前 @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn create_program(mut state: Glsl<'_>, (): ()) -> Result<Answer, Halt> {
    state.answer(|_, shaders| Ok(shaders.program_made()))
}

/// `glDeleteShader(shader)`。
///
/// # 契約
/// - 後: 付いていれば、外すまで残す @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn delete_shader(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| shaders.delete_shader(name).map(|()| 0))
}

/// `glDeleteProgram(program)`。
///
/// # 契約
/// - 後: 使っていれば、やめるまで残す @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn delete_program(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| shaders.delete_program(name).map(|()| 0))
}

/// `glIsShader(shader)`。
///
/// # 契約
/// - 後: シェーダーの名前なら 1 @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn is_shader(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| Ok(u32::from(shaders.is_shader(name))))
}

/// `glIsProgram(program)`。
///
/// # 契約
/// - 後: プログラムの名前なら 1 @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn is_program(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| Ok(u32::from(shaders.is_program(name))))
}

/// `glShaderSource(shader, count, string, length)`。
///
/// # 契約
/// - 後: 文字列を続けたものをソースにする。数が負なら GL_INVALID_VALUE @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn shader_source(mut state: Glsl<'_>, (GlEnum(name), GlInt(count), texts, lengths): (GlEnum, GlInt, PointerList, Va)) -> Result<Answer, Halt> {
    let Some(count) = state.act(|_, shaders| {
        shaders.shader(name)?;
        u32::try_from(count).map_err(|_| GlError::InvalidValue)
    }) else {
        return Ok(Answer::new(0));
    };
    let source = state.texts(count, texts, lengths)?;
    state.answer(|_, shaders| {
        if source.len() > MOST_SOURCE {
            return Err(GlError::OutOfMemory);
        }
        shaders.shader(name)?.source = source;
        Ok(0)
    })
}

/// `glCompileShader(shader)`。
///
/// # 契約
/// - 拒む: 読める書き方の外のソースは [`GlCase::UnreadShader`]
/// - 後: [`Shaders`] のコンパイルの通り @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn compile_shader(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    match state.act(|_, shaders| shaders.compile(name)).absent(Absent::Declined, Compiled::Answered) {
        Compiled::Answered => Ok(Answer::new(0)),
        Compiled::Unread => Err(Halt::Refused(GlCase::UnreadShader.into())),
    }
}

/// `glAttachShader(program, shader)`。
///
/// # 契約
/// - 後: 付ける。二度目は GL_INVALID_OPERATION @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn attach_shader(mut state: Glsl<'_>, (GlEnum(program), GlEnum(shader)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| shaders.attach(program, shader).map(|()| 0))
}

/// `glDetachShader(program, shader)`。
///
/// # 契約
/// - 後: 外す。消すように言われたシェーダーは、ここで消える @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn detach_shader(mut state: Glsl<'_>, (GlEnum(program), GlEnum(shader)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| shaders.detach(program, shader).map(|()| 0))
}

/// `glLinkProgram(program)`。
///
/// # 契約
/// - 後: [`Shaders`] のリンクの通り @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn link_program(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| shaders.link_up(name).map(|()| 0))
}

/// `glValidateProgram(program)`。
///
/// # 契約
/// - 後: リンクできていれば、使える @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn validate_program(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|_, shaders| {
        let program = shaders.program(name)?;
        program.validated = program.linked.is_some();
        Ok(0)
    })
}
