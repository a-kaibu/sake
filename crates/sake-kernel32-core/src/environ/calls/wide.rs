//! UTF-16 で環境を読み書きし展開する関数。

use sake_num::host_len;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::narrow::broken;
use super::{MAX_TEXT, Variables, bad_name};
use crate::cases::Kernel32Case;
use crate::environ::expand::substituted;
use crate::environ::{Text, whole_before};

/// TRUE と FALSE。
const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 入れ物へ書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Written {
    /// 値と終わりの 0。
    Value,
    /// 終わりの 0 だけ。
    Empty,
    /// 何も書かない (大きさ 0)。
    Nothing,
}

/// 終わりの 0 を含めて `whole` 単位の値を、大きさ `size` 単位の入れ物へ読むときに書くものと、返す値。
///
/// # 契約
/// - 後: 収まれば値と `whole - 1`、収まらなければ終わりの 0 だけ (大きさ 0 なら何も書かない) と `whole` @kani(environ_wide_answer) @test(sake::guests wideenv::the_default_host_matches_windows)
pub(super) const fn answer(whole: u32, size: u32) -> (Written, u32) {
    match size {
        0 => (Written::Nothing, whole),
        _ if whole <= size => (Written::Value, whole.saturating_sub(1)),
        _ => (Written::Empty, whole),
    }
}

/// UTF-16 の単位を、終わりの 0 をつけたバイトにする。
fn ended(units: &[u16]) -> Vec<u8> {
    units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// 無い変数は ENVVAR_NOT_FOUND で 0。収まらなければ先頭に 0 だけを書いて (大きさ 0 なら書かない) 0 を含めた要る単位の数。収まれば
/// 0 で終えて書き、長さを返す。変数があれば最後のエラーは変えない。
///
/// # Errors
///
/// 読み書きできないか、名前が長すぎるか、内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_wide_variable_comes_back_as_set) @test(sake::guests wideenv::the_default_host_matches_windows)
pub fn get_environment_variable_w(mut state: Variables<'_>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    let name = read_name(&mut state, name)?;
    let Some(found) = state.environment.find(&name, state.code_page).map_err(broken)? else {
        return Ok(Answer::fail(WinError::ENVVAR_NOT_FOUND, 0));
    };
    let whole = u32::try_from(found.value.units.len()).ok().and_then(|units| units.checked_add(1)).ok_or(broken("値の長さ"))?;
    let (written, returned) = answer(whole, size.0);
    match written {
        Written::Value => state.guest.write(buffer, &ended(&found.value.units))?,
        Written::Empty => state.guest.write(buffer, &ended(&[]))?,
        Written::Nothing => {}
    }
    Ok(Answer::new(returned))
}

/// 空の名前か先頭の後に = のある名前は INVALID_PARAMETER。値の指し先が 0 なら消す。そうでなければ値を入れる (長さは限らない)。
///
/// # Errors
///
/// 読めないか、名前が長すぎるか、値を ANSI にできないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_wide_variable_comes_back_as_set) @test(sake::guests wideenv::the_default_host_matches_windows)
pub fn set_environment_variable_w(mut state: Variables<'_>, (name, value): (Va, Va)) -> Result<Answer, Halt> {
    let name = read_name(&mut state, name)?;
    if bad_name(&name, u16::from(b'=')) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let value = if value.get() == 0 {
        None
    } else {
        Some(state.guest.wide_string(value, usize::MAX)?.ok_or(broken("終わりの 0 まで読んだ値が無い"))?)
    };
    let code_page = state.code_page;
    let text = |units| Text::from_units(units, code_page).ok_or(Halt::Refused(Kernel32Case::ValueNotAnsi.into()));
    let name = text(name)?;
    let value = value.map(text).transpose()?;
    state.environment.set(name, value, code_page).map_err(broken)?;
    Ok(Answer::new(TRUE))
}

/// 0 を含めた展開の単位の数を返し、収まれば全てを書き、収まらなければ [`whole_before`] までと終わりの 0 を書く。最後のエラーは
/// 変えない。
///
/// # Errors
///
/// 読み書きできないか、長すぎるか、扱わない文字か、そのまま残した % のある文字が収まらないか、内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_wide_string_expands_whole_values) @test(sake::guests x64expand::the_default_host_matches_windows)
pub fn expand_environment_strings_w(mut state: Variables<'_>, (source, dest, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    let source = read_name(&mut state, source)?;
    let (environment, code_page) = (&*state.environment, state.code_page);
    let expanded = substituted(&source, |name| Ok(environment.find(name, code_page)?.map(|found| found.value.units)))
        .map_err(broken)?
        .map_err(|case| Halt::Refused(case.into()))?;
    let text = expanded.text.as_slice();
    let needed = u32::try_from(text.len()).ok().and_then(|units| units.checked_add(1)).ok_or(broken("値の長さ"))?;
    if size.0 == 0 {
        return Ok(Answer::new(needed));
    }
    // そのまま残した % のある文字が収まらないときの書き方は、実機で終わりの 0 が無い例があり、規則が分かっていない。
    if expanded.kept && host_len(size.0) <= text.len() {
        return Err(Halt::Refused(Kernel32Case::ExpandTruncatedKeptName.into()));
    }
    // 収まらなければ、入るだけの単位と終わりの 0 を書く (変数の値は全体が入らなければ書かない)。
    let room = host_len(size.0).saturating_sub(1).min(text.len());
    let fits = text.get(..whole_before(room, &expanded.values)).ok_or(broken("展開した文字の切れ目"))?;
    state.guest.write(dest, &ended(fits))?;
    Ok(Answer::new(needed))
}

/// 変数の名前を UTF-16 で読む。長すぎれば扱わない使い方。
fn read_name(state: &mut Variables<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    state.guest.wide_string(at, MAX_TEXT.saturating_add(1))?.ok_or(Halt::Refused(Kernel32Case::NameOver32767Chars.into()))
}
