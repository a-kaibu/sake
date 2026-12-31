//! 8.3 の名前の調べ (kernel32 の `CheckNameLegalDOS8Dot3A`・`CheckNameLegalDOS8Dot3W`)。
//!
//! Windows 実機 (guest/localeids.golden の legal) で測った: 名前を大文字の OEM のバイトにし、8 バイトまでの名前と、点と 3 バイトまでの
//! 拡張子なら使える。空の名前と `.`・`..` も使える。名前と拡張子の終わりの空白、二つ目の点、OEM に無い文字と OEM の大文字の表に無い
//! 記号は使えない。

#[cfg(test)]
mod tests;

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::files::dosname::{SPACE, short_name};
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{PathError, decode};
use sake_kernel32_core::files::names::NamePage;
use crate::directories::Directories;

/// 読む文字列の長さの上限 (Windows の UNICODE_STRING に収まる単位の数)。
const MAX_TEXT: usize = 0x7FFF;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 二つの関数の引数 (名前・OEM の入れ物・その大きさ・空白を含むかの出力・使えるかの出力)。
type Asked = (Va, Va, DataLength, Va, Va);

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// NULL でない名前 `at` の単位の並び (ANSI は実行のコードページで読む)。
fn units_at(state: &mut dyn Directories, chars: Encoding, at: Va) -> Result<Vec<u16>, Halt> {
    // SetFileApisToOEM に関わらず ANSI で読む。
    let page = NamePage::ansi(state.code_page());
    let limit = MAX_TEXT.saturating_add(1);
    match chars {
        Encoding::Wide => state.guest().wide_string(at, limit)?.ok_or(refused(Kernel32Case::TextTooLong)),
        Encoding::Ansi => {
            let bytes = state.guest().c_string(at, limit)?.ok_or(refused(Kernel32Case::TextTooLong))?;
            decode(&bytes, page).map_err(|error| match error {
                PathError::Guest(_) => refused(Kernel32Case::InvalidName),
                PathError::Unsupported(case) => refused(case),
            })
        }
    }
}

/// 名前 `name` の、大文字の OEM のバイト。8.3 の名前でなければ `None`。
///
/// # 契約
/// - 拒む: 932 の設定で ASCII の外の文字を含む名前は扱わない使い方
/// - 後: 8.3 の名前なら大文字の OEM のバイト、使えない名前は `None` @test(a_short_name_fits_the_buffer) @test(sake::guests localeids::the_default_host_matches_windows)
fn oem_name(name: &[u16], code_page: CodePage) -> Result<Option<Vec<u8>>, Kernel32Case> {
    if code_page == CodePage::Japanese && name.iter().any(|unit| *unit >= 0x80) {
        return Err(Kernel32Case::NonAsciiName);
    }
    Ok(short_name(name))
}

/// 二つの関数の手順。
fn check_name(state: &mut dyn Directories, chars: Encoding, (name, oem, size, spaces, legal): Asked) -> Result<Answer, Halt> {
    if name.get() == 0 || legal.get() == 0 || (oem.get() == 0 && size.0 != 0) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let code_page = state.code_page();
    let name = units_at(state, chars, name)?;
    let found = oem_name(&name, code_page).map_err(refused)?;
    if let Some(bytes) = &found {
        let spaced = u32::from(bytes.contains(&SPACE)).to_le_bytes();
        let mut text = bytes.clone();
        text.push(0);
        if oem.get() != 0 && usize::try_from(size.0).is_ok_and(|size| size < text.len()) {
            return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE));
        }
        for (at, value) in [(oem, text.as_slice()), (spaces, spaced.as_slice())] {
            if at.get() != 0 {
                state.guest().write(at, value)?;
            }
        }
    }
    state.guest().write(legal, &u32::from(found.is_some()).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `CheckNameLegalDOS8Dot3A(名前, OEM の入れ物, 大きさ, 空白を含むか, 使えるか)`。
///
/// # 契約
/// - 拒む: 長すぎる名前、実行のコードページで読めない名前、932 の設定で ASCII の外の文字を含む名前は扱わない使い方。読み書きできなければアクセス違反
/// - 後: 名前か使えるかの番地が NULL、NULL の入れ物に大きさがあれば FALSE と ERROR_INVALID_PARAMETER、使える名前と終わりの 0 が入れ物に収まらなければ何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER。他は TRUE で、使える名前なら NULL でない出力に OEM の名前と空白を含むかを書いてから使えるかに 1、使えなければ 0 だけを書く (最後のエラーは変えない) @test(a_short_name_fits_the_buffer) @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn check_name_legal_a(state: &mut dyn Directories, asked: Asked) -> Result<Answer, Halt> {
    check_name(state, Encoding::Ansi, asked)
}

/// `CheckNameLegalDOS8Dot3W(名前, OEM の入れ物, 大きさ, 空白を含むか, 使えるか)`。
///
/// # 契約
/// - 後: UTF-16 の名前の [`check_name_legal_a`] @test(a_short_name_fits_the_buffer) @test(sake::guests localeids::the_default_host_matches_windows)
///
/// # Errors
/// [`check_name_legal_a`] と同じ。
pub fn check_name_legal_w(state: &mut dyn Directories, asked: Asked) -> Result<Answer, Halt> {
    check_name(state, Encoding::Wide, asked)
}
