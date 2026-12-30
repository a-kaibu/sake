//! 有効な一様変数と属性の問い合わせ。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Glsl;
use crate::cases::GlCase;
use crate::error::GlError;
use crate::shader::listing::Which;

/// `index` 番の一覧の名前・大きさ・型を書く。
fn active(mut state: Glsl<'_>, which: Which, (program, index, room): (u32, u32, i32), (length, size, kind, name): (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let held = state.act(|_, shaders| {
        let room = u32::try_from(room).map_err(|_| GlError::InvalidValue)?;
        let Some(mut listed) = shaders.listed(program, which)? else { return Ok(None) };
        let at = crate::number::index(index);
        if at >= listed.len() {
            return Err(GlError::InvalidValue);
        }
        Ok(Some((room, listed.swap_remove(at))))
    });
    match held {
        Some(Some((room, entry))) => {
            // 大きさ 0 でも、終わりの 0 は書く。
            if room == 0 {
                state.guest.write(name, &[0])?;
            }
            state.copy_text(&entry.name, room, length, name)?;
            state.put(size, Some(entry.size))?;
            state.put(kind, Some(entry.word))
        }
        Some(None) => Err(Halt::Refused(GlCase::UnsettledActive.into())),
        None => Ok(Answer::new(0)),
    }
}

/// `glGetActiveUniform(program, index, bufSize, length, size, type, name)`。
///
/// # 契約
/// - 拒む: 一覧を決めきれないプログラムは [`GlCase::UnsettledActive`]
/// - 後: 有効な一様変数の名前・大きさ・型を書く。誤りなら何も書かない @test(sake::guests gl2active::the_default_host_matches_windows)
pub fn active_uniform(
    state: Glsl<'_>,
    (GlEnum(program), GlEnum(index), GlInt(room), length, size, kind, name): (GlEnum, GlEnum, GlInt, Va, Va, Va, Va),
) -> Result<Answer, Halt> {
    active(state, Which::Uniforms, (program, index, room), (length, size, kind, name))
}

/// `glGetActiveAttrib(program, index, bufSize, length, size, type, name)`。
///
/// # 契約
/// - 拒む: 一覧を決めきれないプログラムは [`GlCase::UnsettledActive`]
/// - 後: 有効な属性の名前・大きさ・型を書く。誤りなら何も書かない @test(sake::guests gl2active::the_default_host_matches_windows)
pub fn active_attribute(
    state: Glsl<'_>,
    (GlEnum(program), GlEnum(index), GlInt(room), length, size, kind, name): (GlEnum, GlEnum, GlInt, Va, Va, Va, Va),
) -> Result<Answer, Halt> {
    active(state, Which::Attributes, (program, index, room), (length, size, kind, name))
}
