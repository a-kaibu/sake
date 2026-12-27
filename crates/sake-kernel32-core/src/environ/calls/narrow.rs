//! ANSI のバイトで環境を読み書きする関数。

use sake_core::end::Broken;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{MAX_TEXT, Variables, bad_name};
use crate::cases::Kernel32Case;
use crate::environ::Text;

/// TRUE と FALSE。
const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 無い変数は ENVVAR_NOT_FOUND で 0、値が 32767 バイト以上なら NOT_ENOUGH_MEMORY で 0。収まらなければ何も書かず 0 を含めた要る大きさ。
/// 収まれば 0 で終えて書き長さを返す。
///
/// # Errors
///
/// 読み書きできないか、名前が長すぎるか、内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_variable_comes_back_as_set) @test(sake::guests environ::the_default_host_matches_windows)
pub fn get_environment_variable_a(mut state: Variables<'_>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    let name = read_name(&mut state, name)?;
    let name = Text::from_bytes(name, state.code_page).map_err(broken)?;
    let Some(found) = state.environment.find(&name.units, state.code_page).map_err(broken)? else {
        return Ok(Answer::fail(WinError::ENVVAR_NOT_FOUND, 0));
    };
    let mut value = found.value.bytes;
    if value.len() >= MAX_TEXT {
        return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
    }
    let length = u32::try_from(value.len()).map_err(|_| broken("値の長さ"))?;
    if length >= size.0 {
        // 収まらなければ、0 を含めた要る大きさを返し、何も書かない。
        return Ok(Answer::new(length.saturating_add(1)));
    }
    value.push(0);
    state.guest.write(buffer, &value)?;
    Ok(Answer::new(length))
}

/// 空の名前か先頭の後に = のある名前、32766 バイトを超える値は INVALID_PARAMETER。値の指し先が 0 なら消す。そうでなければ値を入れる
/// (既にある変数は元の綴りを保つ)。
///
/// # Errors
///
/// 読めないか、名前が長すぎるか、内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_variable_comes_back_as_set) @test(sake::guests environ::the_default_host_matches_windows)
pub fn set_environment_variable_a(mut state: Variables<'_>, (name, value): (Va, Va)) -> Result<Answer, Halt> {
    let name = read_name(&mut state, name)?;
    if bad_name(&name, b'=') {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let value = if value.get() == 0 {
        None
    } else {
        match read_text(&mut state, value)? {
            Some(value) if value.len() < MAX_TEXT => Some(value),
            _ => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        }
    };
    let code_page = state.code_page;
    let name = Text::from_bytes(name, code_page).map_err(broken)?;
    let value = value.map(|value| Text::from_bytes(value, code_page)).transpose().map_err(broken)?;
    state.environment.set(name, value, code_page).map_err(broken)?;
    Ok(Answer::new(TRUE))
}

/// 内部の障害。
pub(super) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// `at` の 0 で終わる文字。長すぎれば `None`。
pub(super) fn read_text(state: &mut Variables<'_>, at: Va) -> Result<Option<Vec<u8>>, Halt> {
    state.guest.c_string(at, MAX_TEXT.saturating_add(1))
}

/// 変数の名前。長すぎれば扱わない使い方。
fn read_name(state: &mut Variables<'_>, at: Va) -> Result<Vec<u8>, Halt> {
    read_text(state, at)?.ok_or(Halt::Refused(Kernel32Case::NameOver32767Chars.into()))
}
