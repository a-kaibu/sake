//! `MultiByteToWideChar` と `WideCharToMultiByte` の UTF-8 (65001) と 437。

use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_mem::guest::le_bytes;
use sake_winapi::step::{Answer, Halt};

use super::convert::{MB_COMPOSITE, MB_PRECOMPOSED, MB_USEGLYPHCHARS, default_byte};
use super::input::{count, multi_byte_input, wide_input, write_out, write_text};
use super::{Conversions, failed, refused};
use crate::cases::Kernel32Case;
use crate::codepage::oem437::{oem437_byte, oem437_unit};
use crate::codepage::{CodePage, utf8};
use crate::word::{FALSE, TRUE};

/// MB_ERR_INVALID_CHARS。
const MB_ERR_INVALID_CHARS: u32 = 0x8;

/// UTF-8 の MultiByteToWideChar が受ける旗 (MB_PRECOMPOSED・MB_COMPOSITE・MB_USEGLYPHCHARS は何も変えない。
/// guest/utf8conv.golden の mflag・mflag2)。
const UTF8_MB_FLAGS: u32 = MB_PRECOMPOSED | MB_COMPOSITE | MB_USEGLYPHCHARS | MB_ERR_INVALID_CHARS;

/// WC_ERR_INVALID_CHARS。
const WC_ERR_INVALID_CHARS: u32 = 0x80;

/// UTF-8 の WideCharToMultiByte が受ける旗 (WC_DISCARDNS 0x10・WC_SEPCHARS 0x20・WC_DEFAULTCHAR 0x40・
/// WC_COMPOSITECHECK 0x200・WC_NO_BEST_FIT_CHARS 0x400 は何も変えない。guest/utf8conv.golden の wflag・wflag2)。
const UTF8_WC_FLAGS: u32 = 0x10 | 0x20 | 0x40 | WC_ERR_INVALID_CHARS | 0x200 | 0x400;

/// MultiByteToWideChar の 437。引数の誤りは呼ぶ側で調べてある。
///
/// # 契約
/// - 拒む: MB_PRECOMPOSED の他の旗、読めない・書けないメモリは `Unsupported`
/// - 後: バイトごとの文字を書く。入れ物が足りなければ入るだけ書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) 単位の数 @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 出力先を書けなければ止める
pub(super) fn oem437_to_wide(state: &mut dyn Conversions, (flags, text, text_len, wide, wide_len): (Flags, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    if flags.0 != 0 && flags.0 != MB_PRECOMPOSED {
        return Err(refused(Kernel32Case::UnmeasuredFlagOnWindows));
    }
    let (bytes, capacity) = multi_byte_input(state, (text, text_len, wide_len))?;
    let mut units: Vec<u16> = bytes.iter().map(|&byte| oem437_unit(byte)).collect();
    let short = capacity.is_some_and(|room| room < units.len());
    if let Some(room) = capacity {
        units.truncate(room);
        write_text(&mut state.guest(), (text, bytes.len()), wide, &le_bytes(&units))?;
    }
    if short {
        return Ok(failed(WinError::INSUFFICIENT_BUFFER));
    }
    Ok(Answer::new(count(units.len())?))
}

/// WideCharToMultiByte の 437。引数の誤りは呼ぶ側で調べてある。
///
/// # 契約
/// - 拒む: 旗があるか、437 に無い文字 (Windows は近い字にする) があるか、読めない・書けないメモリは `Unsupported`
/// - 後: 文字ごとのバイトを書き、used には FALSE。入れ物が足りなければ入るだけ書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) バイトの数 @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 出力先へ書いた後に used を書けなければ止める
pub(super) fn wide_to_oem437(state: &mut dyn Conversions, (flags, wide, wide_len, text, text_len, default_char, used_default): (Flags, Va, DataLength, Va, DataLength, Va, Va)) -> Result<Answer, Halt> {
    if flags.0 != 0 {
        return Err(refused(Kernel32Case::UnmeasuredFlagOnWindows));
    }
    let (units, capacity) = wide_input(state, (wide, wide_len, text_len))?;
    let mut bytes = units.iter().map(|&unit| oem437_byte(unit)).collect::<Option<Vec<u8>>>().ok_or(refused(Kernel32Case::Oem437NearLetter))?;
    // 全ての文字が 437 にあるので、既定の文字は書かない (読めるかは Windows と同じく確かめる)。
    default_byte(state.guest(), CodePage::Western, default_char.get())?;
    let short = capacity.is_some_and(|room| room < bytes.len());
    if let Some(room) = capacity {
        bytes.truncate(room);
        write_text(&mut state.guest(), (wide, units.len().saturating_mul(2)), text, &bytes)?;
    }
    if used_default.get() != 0 {
        write_out(&mut state.guest(), used_default.get(), &FALSE.to_le_bytes())?;
    }
    if short {
        return Ok(failed(WinError::INSUFFICIENT_BUFFER));
    }
    Ok(Answer::new(count(bytes.len())?))
}

/// MultiByteToWideChar(CP_UTF8)。引数の誤りは呼ぶ側で調べてある。
///
/// # 契約
/// - 拒む: 扱わない使い方 (読めない・書けないメモリ、重なる入れ物) は `Unsupported`
/// - 後: 旗が UTF8_MB_FLAGS の外なら ERROR_INVALID_FLAGS で 0。MB_ERR_INVALID_CHARS で変換できない列があれば何も書かずに ERROR_NO_UNICODE_TRANSLATION で 0。入れ物が足りなければ入るだけの単位を書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) 単位の数 (最後のエラーは変えない) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 出力先を書けなければ止める
pub(super) fn utf8_to_wide(state: &mut dyn Conversions, (flags, text, text_len, wide, wide_room): (Flags, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    if flags.0 & !UTF8_MB_FLAGS != 0 {
        return Ok(failed(WinError::INVALID_FLAGS));
    }
    let (bytes, capacity) = multi_byte_input(state, (text, text_len, wide_room))?;
    let decoded = utf8::decode(&bytes, capacity);
    if decoded.invalid && flags.0 & MB_ERR_INVALID_CHARS != 0 {
        return Ok(failed(WinError::NO_UNICODE_TRANSLATION));
    }
    if capacity.is_some() {
        write_text(&mut state.guest(), (text, bytes.len()), wide, &le_bytes(&decoded.units))?;
    }
    if decoded.short {
        return Ok(failed(WinError::INSUFFICIENT_BUFFER));
    }
    Ok(Answer::new(count(decoded.units.len())?))
}

/// WideCharToMultiByte(CP_UTF8)。引数の誤りは呼ぶ側で調べてある。`lpDefaultChar` は読まない (組にならない代用は
/// いつも U+FFFD になる。guest/utf8conv.golden の wdef.high)。
///
/// # 契約
/// - 拒む: 扱わない使い方 (読めない・書けないメモリ、重なる入れ物) は `Unsupported`
/// - 後: 旗が UTF8_WC_FLAGS の外なら ERROR_INVALID_FLAGS で 0。`used` が NULL でなければ列に組にならない代用があったかを書く。WC_ERR_INVALID_CHARS で組にならない代用があれば ERROR_NO_UNICODE_TRANSLATION で 0。入れ物が足りなければ入るだけの文字を書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) バイトの数 (最後のエラーは変えない) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 出力先か `used` を書けなければ止める
pub(super) fn wide_to_utf8(state: &mut dyn Conversions, (flags, wide, wide_len, text, text_room, used): (Flags, Va, DataLength, Va, DataLength, Va)) -> Result<Answer, Halt> {
    if flags.0 & !UTF8_WC_FLAGS != 0 {
        return Ok(failed(WinError::INVALID_FLAGS));
    }
    let (units, capacity) = wide_input(state, (wide, wide_len, text_room))?;
    let filled = utf8::encode(&units, capacity);
    if used.get() != 0 {
        write_out(&mut state.guest(), used.get(), &(if filled.invalid { TRUE } else { FALSE }).to_le_bytes())?;
    }
    if filled.invalid && flags.0 & WC_ERR_INVALID_CHARS != 0 {
        return Ok(failed(WinError::NO_UNICODE_TRANSLATION));
    }
    if capacity.is_some() {
        write_text(&mut state.guest(), (wide, units.len().saturating_mul(2)), text, &filled.bytes)?;
    }
    if filled.short {
        return Ok(failed(WinError::INSUFFICIENT_BUFFER));
    }
    Ok(Answer::new(count(filled.bytes.len())?))
}
