//! `MultiByteToWideChar` と `WideCharToMultiByte` の 932・1252。

use sake_winapi::args::{CodePageNumber, DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Short, Va};
use sake_winapi::step::{Answer, Halt};

use super::decode::{Decoding, Written, decode_into};
use super::input::{count, multi_byte_input, wide_input, write_out, write_text};
use super::unicode::{oem437_to_wide, utf8_to_wide, wide_to_oem437, wide_to_utf8};
use super::{Conversion, Conversions, failed, flags, refused, usable};
use crate::cases::Kernel32Case;
use crate::codepage::cp932::{self, Invalid};
use crate::codepage::{CP932_INFO, CodePage, Filled, encode_into};
use crate::word::{FALSE, TRUE};

/// `MB_PRECOMPOSED`。
pub(super) const MB_PRECOMPOSED: u32 = 0x1;

/// `MB_COMPOSITE`。
pub(super) const MB_COMPOSITE: u32 = 0x2;

/// `MB_USEGLYPHCHARS`。
pub(super) const MB_USEGLYPHCHARS: u32 = 0x4;

/// 引数の型: コードページ・旗・入力と長さ・出力と大きさ。
type Widened = (CodePageNumber, Flags, Va, DataLength, Va, DataLength);

/// 引数の型: [`Widened`] に既定の文字と使ったかの出力。
type Narrowed = (CodePageNumber, Flags, Va, DataLength, Va, DataLength, Va, Va);

/// 既定の文字 (`lpDefaultChar` が NULL なら `?`。932 でも 1252 でも同じ)。実機は最初のバイトだけを使う。
///
/// # 契約
/// - 拒む: 読めない番地と、932 の先頭のバイトで始まる既定の文字は `Unsupported`
/// - 後: `at` が 0 なら CPINFO の既定の文字、それ以外なら `at` の最初のバイト @test(sake::guests cp932::the_default_host_matches_windows)
pub(super) fn default_byte(mut guest: Guest<'_>, page: CodePage, at: u32) -> Result<u8, Halt> {
    let [byte, _] = CP932_INFO.default_char;
    if at == 0 {
        return Ok(byte);
    }
    let byte = match guest.read(Va::new(at)) {
        Ok(byte) => byte,
        Err(Halt::Fault(_)) => return Err(refused(Kernel32Case::UnreadableWritableMemory)),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(other),
    };
    let [byte] = byte;
    if page == CodePage::Japanese && cp932::is_lead(byte) {
        return Err(refused(Kernel32Case::DefaultCharLeadByte));
    }
    Ok(byte)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MultiByteToWideChar (932・1252・65001) と同じ値・最後のエラーコード・出力先の内容 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 出力先へ書いた後に書けないメモリに出会えば、書いた分を残して止める
///
/// # Errors
/// 測っていない使い方。
pub fn multi_byte_to_wide_char(
    state: &mut dyn Conversions,
    (code_page, flags, text, text_len, wide, wide_len): Widened,
) -> Result<Answer, Halt> {
    let Some(conversion) = usable(state, code_page.0, (text, text_len, wide, wide_len))? else {
        return Ok(failed(WinError::INVALID_PARAMETER));
    };
    let page = match conversion {
        Conversion::Table(page) => page,
        Conversion::Oem437 => return oem437_to_wide(state, (flags, text, text_len, wide, wide_len)),
        Conversion::Utf8 | Conversion::Missing => return utf8_to_wide(state, (flags, text, text_len, wide, wide_len)),
    };
    // MB_PRECOMPOSED (0x1) と MB_USEGLYPHCHARS (0x4) は、実機で 932 と 1252 のどの列も変えなかった。
    let how = match flags.0 {
        0 | MB_PRECOMPOSED | MB_USEGLYPHCHARS => Decoding { invalid: Invalid::Replace, composite: false },
        MB_COMPOSITE => Decoding { invalid: Invalid::Replace, composite: true },
        0x8 | 0x9 | 0xC => Decoding { invalid: Invalid::Fail, composite: false },
        0xA => Decoding { invalid: Invalid::Fail, composite: true },
        0x10 | 0x20 | 0x40 | 0x80 | 0x100 | 0x8000_0000 => return Ok(failed(WinError::INVALID_FLAGS)),
        _ => return Err(refused(Kernel32Case::UnmeasuredFlagOnWindows)),
    };
    let (bytes, capacity) = multi_byte_input(state, (text, text_len, wide_len))?;
    let Some(written) = decode_into(&bytes, page, how, capacity) else {
        return Err(refused(Kernel32Case::CompositeAcrossBuffer));
    };
    let (units, error) = match written {
        Written::Done(units) => (units, None),
        Written::Untranslatable(units) => (units, Some(WinError::NO_UNICODE_TRANSLATION)),
        Written::Short(units) => (units, Some(WinError::INSUFFICIENT_BUFFER)),
    };
    if capacity.is_some() {
        let bytes_written: Short<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        write_text(&mut state.guest(), (text, bytes.len()), wide, &bytes_written)?;
    }
    match error {
        Some(error) => Ok(failed(error)),
        None => Ok(Answer::new(count(units.len())?)),
    }
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の WideCharToMultiByte (932・1252・65001) と同じ値・最後のエラーコード・出力先と used の内容 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 出力先へ書いた後に used を書けなければ、書いた分を残して止める
///
/// # Errors
/// 測っていない使い方。
pub fn wide_char_to_multi_byte(
    state: &mut dyn Conversions,
    (code_page, flags, wide, wide_len, text, text_len, default_char, used_default): Narrowed,
) -> Result<Answer, Halt> {
    let Some(conversion) = usable(state, code_page.0, (wide, wide_len, text, text_len))? else {
        return Ok(failed(WinError::INVALID_PARAMETER));
    };
    let page = match conversion {
        Conversion::Table(page) => page,
        Conversion::Oem437 => return wide_to_oem437(state, (flags, wide, wide_len, text, text_len, default_char, used_default)),
        Conversion::Utf8 | Conversion::Missing => return wide_to_utf8(state, (flags, wide, wide_len, text, text_len, used_default)),
    };
    let Some(flags) = flags::read(flags.0)? else {
        return Ok(failed(WinError::INVALID_FLAGS));
    };
    let (units, capacity) = wide_input(state, (wide, wide_len, text_len))?;
    let best_fit = flags.best_fit(&units)?;
    let default = default_byte(state.guest(), page, default_char.get())?;
    let Filled { bytes, short, used } = encode_into(&units, page, best_fit, default, capacity);
    let error = short.then_some(WinError::INSUFFICIENT_BUFFER);
    if capacity.is_some() {
        write_text(&mut state.guest(), (wide, units.len().saturating_mul(2)), text, &bytes)?;
    }
    if used_default.get() != 0 {
        write_out(&mut state.guest(), used_default.get(), &(if used { TRUE } else { FALSE }).to_le_bytes())?;
    }
    match error {
        Some(error) => Ok(failed(error)),
        None => Ok(Answer::new(count(bytes.len())?)),
    }
}
