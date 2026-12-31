//! 問い合わせの関数: 値、ソース、ログ、付けたシェーダーの名前。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Glsl;
use crate::cases::GlCase;
use crate::error::GlError;
use crate::shader::Shaders;
use crate::shader::listing::Which;

impl Glsl<'_> {
    /// 文字列を `size` バイトの所へ、終わりの 0 を付けて写し、写した長さを `length` に書く。
    pub(super) fn copy_text(&mut self, text: &[u8], size: u32, length: Va, out: Va) -> Result<(), Halt> {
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
pub(super) fn empty_log(mut state: Glsl<'_>, size: i32, length: Va, out: Va, named: impl FnOnce(&mut Shaders) -> Result<(), GlError>) -> Result<Answer, Halt> {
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

/// シェーダー `name` の問い合わせ `pname` の値。
pub(super) fn shader_value(shaders: &mut Shaders, name: u32, pname: u32) -> Result<u32, GlError> {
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
}

/// 問い合わせの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Told {
    /// 値。
    Value(u32),
    /// 有効な一覧を決めきれない。
    Unsettled,
}

impl From<Option<u32>> for Told {
    fn from(value: Option<u32>) -> Told {
        match value {
            Some(value) => Told::Value(value),
            None => Told::Unsettled,
        }
    }
}

/// プログラム `name` の問い合わせ `pname` の値。
pub(super) fn program_value(shaders: &mut Shaders, name: u32, pname: u32) -> Result<Told, GlError> {
    let program = shaders.program(name)?;
    let held = match pname {
        0x8b80 => u32::from(program.doomed),
        0x8b82 => u32::from(program.linked.is_some()),
        0x8b83 => u32::from(program.validated),
        0x8b84 => 0,
        0x8b85 => u32::try_from(program.attached.len()).map_err(|_| GlError::OutOfMemory)?,
        0x8b86 => return counted(shaders, name, Which::Uniforms).map(Told::from),
        0x8b87 => return longest(shaders, name, Which::Uniforms).map(Told::from),
        0x8b89 => return counted(shaders, name, Which::Attributes).map(Told::from),
        0x8b8a => return longest(shaders, name, Which::Attributes).map(Told::from),
        _ => return Err(GlError::InvalidEnum),
    };
    Ok(Told::Value(held))
}

/// `glGetShaderiv(shader, pname, params)`。
///
/// # 契約
/// - 後: 問い合わせの値を書く。誤りなら書かない @test(sake::guests gl2program::the_default_host_matches_windows)
pub fn get_shader(mut state: Glsl<'_>, (GlEnum(name), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|_, shaders| shader_value(shaders, name, pname));
    state.put(out, value)
}

/// `glGetProgramiv(program, pname, params)`。
///
/// # 契約
/// - 拒む: 有効な一覧を決めきれないプログラムの一覧の問い合わせは [`GlCase::UnsettledActive`]
/// - 後: 問い合わせの値を書く。誤りなら書かない @test(sake::guests gl2active::the_default_host_matches_windows)
pub fn get_program(mut state: Glsl<'_>, (GlEnum(name), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|_, shaders| program_value(shaders, name, pname));
    state.write_value(value, out)
}

impl Glsl<'_> {
    /// 一覧を決めきれた値を `out` へ書く。
    pub(super) fn write_value(&mut self, value: Option<Told>, out: Va) -> Result<Answer, Halt> {
        match value {
            Some(Told::Unsettled) => Err(Halt::Refused(GlCase::UnsettledActive.into())),
            Some(Told::Value(value)) => self.put(out, Some(value)),
            None => Ok(Answer::new(0)),
        }
    }
}

/// 有効な一覧の数。決めきれなければ `None`。
fn counted(shaders: &mut Shaders, program: u32, which: Which) -> Result<Option<u32>, GlError> {
    let listed = shaders.listed(program, which)?;
    listed.map(|listed| u32::try_from(listed.len()).map_err(|_| GlError::OutOfMemory)).transpose()
}

/// 有効な一覧の一番長い名前の、終わりの 0 を含む長さ。空なら 0。
fn longest(shaders: &mut Shaders, program: u32, which: Which) -> Result<Option<u32>, GlError> {
    let listed = shaders.listed(program, which)?;
    listed
        .map(|listed| {
            let longest = listed.iter().map(|entry| entry.name.len().saturating_add(1)).max();
            u32::try_from(longest.absent(Absent::NotFound, 0)).map_err(|_| GlError::OutOfMemory)
        })
        .transpose()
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
