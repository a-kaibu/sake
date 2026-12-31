//! 機械のフォントで、文字のバイトから符号位置と送り幅を引く。

use sake::end::End;
use sake::win::api::unsupported;
use sake_kernel32_core::codepage::drawn_japanese;

use super::{font, system};
use crate::Gdi;
use crate::cases::Gdi32Case;
use crate::text::system_error;

/// 機械のフォントで文字のバイト `code` の符号位置。ASCII の印字できる文字のほかは、測った 1252 の字だけ。
///
/// # 契約
/// - 拒む: 制御文字 (0x00-0x1F・0x7F) は ControlCharacter、測っていない 0x80 以上は NonAsciiCharacter、[`system::fitted::byte_code`] の拒むもの
/// - 後: 符号位置 @test(sake::guests shellwest::the_default_host_matches_windows)
pub(super) fn code_of(gdi: &Gdi, api: &'static str, face: system::SystemFace, logical: &font::Font, byte: u8) -> Result<u32, End> {
    match byte {
        0x20..=0x7E => Ok(u32::from(byte)),
        0x00..=0x1F | 0x7F => Err(unsupported(api, Gdi32Case::ControlCharacter)),
        _ => system::fitted::byte_code(&gdi.system, face, logical, byte)
            .map_err(|error| system_error(api, error))?
            .ok_or_else(|| unsupported(api, Gdi32Case::NonAsciiCharacter)),
    }
}

/// 機械のフォントで文字のバイト `byte` の送り幅。
///
/// # 契約
/// - 拒む: [`code_of`] の拒むもの、255 を超える値は NonAsciiCharacter、[`system::advance`] の拒むもの
/// - 後: その文字の送り幅 (Windows 実機 guest/sysfont.golden の widths・letters、guest/shellwest.golden) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests shellwest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Gdi, &str, system::SystemFace, &font::Font, u32) -> Result<i32, End>)]
pub(super) fn system_advance(gdi: &Gdi, api: &'static str, face: system::SystemFace, logical: &font::Font, code: u32) -> Result<i32, End> {
    let byte = u8::try_from(code).map_err(|_| unsupported(api, Gdi32Case::NonAsciiCharacter))?;
    let code = code_of(gdi, api, face, logical, byte)?;
    system::advance(&gdi.system, face, logical, code).map_err(|error| system_error(api, error))
}

/// 機械のフォントで測るか描く文字列 `text` の符号位置。
///
/// # 契約
/// - 拒む: 制御文字 (0x00-0x1F・0x7F) は ControlCharacter、[`system::charset`] が SHIFTJIS_CHARSET でない文字集合の文字は [`code_of`] の拒むもの
/// - 後: [`system::charset`] が SHIFTJIS_CHARSET なら 932 のバイトの文字 (文字の無い組は U+30FB)、他は [`code_of`] の文字 @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows)
pub(super) fn system_codes(gdi: &Gdi, api: &'static str, face: system::SystemFace, logical: &font::Font, text: &[u8]) -> Result<Vec<u32>, End> {
    if text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(api, Gdi32Case::ControlCharacter));
    }
    if system::charset(logical.charset(), face.code_page) == Some(system::SHIFTJIS_CHARSET) {
        let units = drawn_japanese(text).ok_or(sake::win::state("置き換える 932 の変換が失敗した"))?;
        return Ok(units.into_iter().map(u32::from).collect());
    }
    text.iter().map(|&byte| code_of(gdi, api, face, logical, byte)).collect()
}
