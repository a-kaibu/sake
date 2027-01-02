//! 地域の名前の解決 (kernel32 の `ResolveLocaleName`)。
//!
//! Windows 実機で測った規則 (guest/sysq.golden の resolve・own・code): 名前は `-` と `_` で区切った部分を後ろから落としながら、
//! 国のある地域の名前か、国の無い名前の解決先を探す。言語・文字・国の形は、文字を抜いた言語・国の地域も探す。見つからない
//! 名前は空になる。英数字と `-`・`_` 以外の文字を持つ名前は ERROR_INVALID_PARAMETER。

#[cfg(test)]
mod tests;

use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calls::Localed;
use super::calls::named::default_locale_name;
use super::names::{Kind, NAMED, NEUTRALS, joint};

sake_core::cases! {
    /// `ResolveLocaleName` の扱わない使い方。
    ResolveCase {
        LongName = "LOCALE_NAME_MAX_LENGTH 以上の長さの名前の解決",
        NullOutput = "NULL の出力先に名前より小さい大きさを渡す ResolveLocaleName",
    }
}

/// 既定の地域を指す名前 (LOCALE_NAME_SYSTEM_DEFAULT)。
const SYSTEM_DEFAULT_NAME: &str = "!x-sys-default-locale";
/// 名前を読む長さの上限 (LOCALE_NAME_MAX_LENGTH)。
const MAX_NAME: usize = 85;
/// 文字の部分 (Latn など) の長さ。
const SCRIPT: usize = 4;

/// 区切りと大小を問わずに名前が同じか。
fn same(known: &str, name: &str) -> bool {
    known.len() == name.len() && known.bytes().zip(name.bytes()).all(|(known, asked)| joint(known).eq_ignore_ascii_case(&joint(asked)))
}

/// 名前そのものが指す地域。
fn exact(name: &str) -> Option<&'static str> {
    let specific = NAMED.iter().find(|named| named.kind == Kind::Specific && !named.name.is_empty() && same(named.name, name));
    specific.map(|named| named.name).or_else(|| NEUTRALS.iter().find(|(known, _)| same(known, name)).map(|&(_, target)| target))
}

/// 区切りを `-` にした名前 `name` の解決先。見つからなければ空。
///
/// # 契約
/// - 後: 後ろの部分を落としながら探した最初の地域 @test(a_name_resolves_by_dropping_parts) @test(sake::guests sysq::the_default_host_matches_windows)
#[must_use]
pub fn resolved(name: &str) -> &'static str {
    let mut rest = name;
    loop {
        if let Some(found) = exact(rest) {
            return found;
        }
        let mut parts = rest.split('-');
        if let (Some(language), Some(script), Some(region), None) = (parts.next(), parts.next(), parts.next(), parts.next())
            && script.len() == SCRIPT
            && let Some(found) = exact(&format!("{language}-{region}"))
        {
            return found;
        }
        let Some((shorter, _)) = rest.rsplit_once('-') else { return "" };
        rest = shorter;
    }
}

/// `ResolveLocaleName(名前, 出力先, 大きさ)`。
///
/// # 契約
/// - 拒む: [`MAX_NAME`] 単位以上の名前と、NULL の出力先に足りない大きさは扱わない使い方。書けなければアクセス違反
/// - 後: NULL と !x-sys-default-locale は既定の地域。名前に英数字と区切り以外があれば 0 と ERROR_INVALID_PARAMETER。大きさ 0 と NULL の出力先は要る単位の数 (終わりの 0 を含む)。収まれば書いてその数、足りなければ入る分と 0 を書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(the_buffer_takes_what_fits) @test(sake::guests sysq::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn resolve_locale_name(mut state: Localed<'_>, (name, out, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    let mut text = String::new();
    let asked = if name.get() == 0 {
        None
    } else {
        Some(state.guest.wide_string(name, MAX_NAME)?.ok_or(Halt::Refused(ResolveCase::LongName.into()))?)
    };
    let found = match asked {
        None => default_locale_name(state.code_page),
        Some(units) => {
            for unit in units {
                let Some(byte) = u8::try_from(unit).ok().filter(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'!')) else {
                    return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
                };
                text.push(char::from(joint(byte)));
            }
            if same(SYSTEM_DEFAULT_NAME, &text) {
                default_locale_name(state.code_page)
            } else if text.contains('!') {
                return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
            } else {
                resolved(&text)
            }
        }
    };
    let mut units: Vec<u16> = found.encode_utf16().collect();
    units.push(0);
    let count = u32::try_from(units.len()).map_err(|_| Halt::Refused(ResolveCase::LongName.into()))?;
    let room = usize::try_from(size.0.cast_signed());
    let fits = room.is_ok_and(|room| room >= units.len());
    if size.0 == 0 {
        return Ok(Answer::new(count));
    }
    if out.get() == 0 {
        return if fits { Ok(Answer::new(count)) } else { Err(Halt::Refused(ResolveCase::NullOutput.into())) };
    }
    if !fits {
        units.truncate(room.map_or(0, |room| room.saturating_sub(1)));
        units.push(0);
    }
    let bytes: Vec<u8> = units.into_iter().flat_map(u16::to_le_bytes).collect();
    state.guest.write(out, &bytes)?;
    Ok(if fits { Answer::new(count) } else { Answer::fail(WinError::INSUFFICIENT_BUFFER, 0) })
}
