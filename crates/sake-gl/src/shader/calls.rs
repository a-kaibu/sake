//! シェーダーとプログラムの関数。誤りは文脈に残し、結果は 0。今の文脈が無ければ何もしない。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::{Compiled, Shaders};
use crate::context::Context;
use crate::error::GlError;
use crate::shared::Shared;

#[cfg(test)]
mod tests;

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
    fn texts(&mut self, count: u32, texts: Va, lengths: Va) -> Result<Vec<u8>, Halt> {
        let mut source = Vec::new();
        for at in 0..count {
            let step = at.wrapping_mul(4);
            let text = Va::new(u32::from_le_bytes(self.guest.read::<4>(Va::new(texts.get().wrapping_add(step)))?));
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

    /// 文字列を `size` バイトの所へ、終わりの 0 を付けて写し、写した長さを `length` に書く。
    fn copy_text(&mut self, text: &[u8], size: u32, length: Va, out: Va) -> Result<(), Halt> {
        let room = crate::number::index(size);
        let copied = text.len().min(room.saturating_sub(1));
        if room > 0 {
            let mut bytes = text.get(..copied).absent(Absent::PastEnd, text).to_vec();
            bytes.push(0);
            self.guest.write(out, &bytes)?;
        }
        self.put(length, u32::try_from(copied).ok().or(Some(0))).map(drop)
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
pub fn shader_source(mut state: Glsl<'_>, (GlEnum(name), GlInt(count), texts, lengths): (GlEnum, GlInt, Va, Va)) -> Result<Answer, Halt> {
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

/// `glGetShaderSource(shader, bufSize, length, source)`。
///
/// # 契約
/// - 後: ソースを終わりの 0 を付けて写す @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn get_shader_source(mut state: Glsl<'_>, (GlEnum(name), GlInt(size), length, out): (GlEnum, GlInt, Va, Va)) -> Result<Answer, Halt> {
    let held = state.act(|_, shaders| {
        let size = u32::try_from(size).map_err(|_| GlError::InvalidValue)?;
        Ok((size, shaders.shader(name)?.source.clone()))
    });
    if let Some((size, source)) = held {
        state.copy_text(&source, size, length, out)?;
    }
    Ok(Answer::new(0))
}

/// `glGetShaderInfoLog` と `glGetProgramInfoLog`。ログは空 (文面は実装が決める)。
fn empty_log(mut state: Glsl<'_>, size: i32, length: Va, out: Va, named: impl FnOnce(&mut Shaders) -> Result<(), GlError>) -> Result<Answer, Halt> {
    let held = state.act(|_, shaders| {
        let size = u32::try_from(size).map_err(|_| GlError::InvalidValue)?;
        named(shaders).map(|()| size)
    });
    if let Some(size) = held {
        state.copy_text(b"", size, length, out)?;
    }
    Ok(Answer::new(0))
}

/// `glGetShaderInfoLog(shader, maxLength, length, infoLog)`。
///
/// # 契約
/// - 後: 空の文字列を写す @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn shader_log(state: Glsl<'_>, (GlEnum(name), GlInt(size), length, out): (GlEnum, GlInt, Va, Va)) -> Result<Answer, Halt> {
    empty_log(state, size, length, out, |shaders| shaders.shader(name).map(drop))
}

/// `glGetProgramInfoLog(program, maxLength, length, infoLog)`。
///
/// # 契約
/// - 後: 空の文字列を写す @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn program_log(state: Glsl<'_>, (GlEnum(name), GlInt(size), length, out): (GlEnum, GlInt, Va, Va)) -> Result<Answer, Halt> {
    empty_log(state, size, length, out, |shaders| shaders.program(name).map(drop))
}

/// `glCompileShader(shader)`。読めないソースは [`Compiled::Unread`] で、呼ぶ側が扱わない使い方にする。
///
/// # 契約
/// - 後: [`Shaders`] のコンパイルの通り @test(sake::guests gl2program::the_default_host_matches_windows)
#[must_use]
pub fn compile_shader(mut state: Glsl<'_>, name: u32) -> Compiled {
    state.act(|_, shaders| shaders.compile(name)).absent(Absent::Declined, Compiled::Answered)
}

/// `glGetShaderiv(shader, pname, params)`。
///
/// # 契約
/// - 後: 問い合わせの値を書く。誤りなら書かない @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn get_shader(mut state: Glsl<'_>, (GlEnum(name), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|_, shaders| {
        let shader = shaders.shader(name)?;
        let source = u32::try_from(shader.source.len()).map_err(|_| GlError::OutOfMemory)?;
        match pname {
            0x8b4f => Ok(shader.word),
            0x8b80 => Ok(u32::from(shader.doomed)),
            0x8b81 => Ok(u32::from(shader.compiled.is_some())),
            0x8b84 => Ok(0),
            0x8b88 => Ok(if source == 0 { 0 } else { source.saturating_add(1) }),
            _ => Err(GlError::InvalidEnum),
        }
    });
    state.put(out, value)
}

/// `glGetProgramiv(program, pname, params)`。
///
/// # 契約
/// - 後: 問い合わせの値を書く。誤りなら書かない @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn get_program(mut state: Glsl<'_>, (GlEnum(name), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|_, shaders| {
        let program = shaders.program(name)?;
        match pname {
            0x8b80 => Ok(u32::from(program.doomed)),
            0x8b82 => Ok(u32::from(program.linked.is_some())),
            0x8b83 => Ok(u32::from(program.validated)),
            0x8b84 => Ok(0),
            0x8b85 => u32::try_from(program.attached.len()).map_err(|_| GlError::OutOfMemory),
            _ => Err(GlError::InvalidEnum),
        }
    });
    state.put(out, value)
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

/// `glGetAttachedShaders(program, maxCount, count, shaders)`。
///
/// # 契約
/// - 後: 付けた順に名前を書く @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn attached_shaders(mut state: Glsl<'_>, (GlEnum(name), GlInt(size), count, out): (GlEnum, GlInt, Va, Va)) -> Result<Answer, Halt> {
    let held = state.act(|_, shaders| {
        let size = u32::try_from(size).map_err(|_| GlError::InvalidValue)?;
        let mut attached = shaders.program(name)?.attached.clone();
        attached.truncate(crate::number::index(size));
        Ok(attached)
    });
    if let Some(attached) = held {
        if !attached.is_empty() {
            state.guest.write(out, &crate::memory::name_list(&attached))?;
        }
        state.put(count, u32::try_from(attached.len()).ok())?;
    }
    Ok(Answer::new(0))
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

/// `glUseProgram(program)`。
///
/// # 契約
/// - 後: 今の文脈の使うプログラムを変える。リンクできていなければ GL_INVALID_OPERATION @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn use_program(mut state: Glsl<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    state.answer(|context, shaders| {
        shaders.switch(context.program, name)?;
        context.program = name;
        Ok(0)
    })
}
