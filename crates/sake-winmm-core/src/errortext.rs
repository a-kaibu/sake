//! waveOut と MCI のエラーの文: waveOutGetErrorTextA/W・mciGetErrorStringA/W。
//!
//! 文は Windows 実機 (英語の版) の winmm が返すもの (guest/wavetext.golden)。SDL 1.2 は waveOutOpen などが
//! 失敗すると、この文を SDL_SetError に渡す。

use sake_num::host_len;
use sake_winapi::args::{DataLength, ErrorCode};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::code::{Bundle, table_code};
use crate::devices::first_count;
use self::mci::MCI_TEXTS;

mod mci;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// エラーの文の関数の、扱わない使い方。
    TextCase {
        UnmeasuredMciText = "測っていない大きさか番号の mciGetErrorStringW",
    }
}

/// BOOL の値。
const FALSE: u32 = 0;
const TRUE: u32 = 1;
/// MMSYSERR_NOERROR・MMSYSERR_BADERRNUM・MMSYSERR_INVALPARAM。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADERRNUM: u32 = 9;
const MMSYSERR_INVALPARAM: u32 = 11;

/// 番号ごとの文 (MMSYSERR_* の 0 から 20 と WAVERR_* の 32 から 35。Windows 実機の文で、文の間は空白二つ)。
const TEXTS: [(u32, &str); 25] = [
    (0, "The specified command was carried out."),
    (1, "Undefined external error."),
    (2, "A device ID has been used that is out of range for your system."),
    (3, "The driver was not enabled."),
    (4, "The specified device is already in use.  Wait until it is free, and then try again."),
    (5, "The specified device handle is invalid."),
    (6, "There is no driver installed on your system."),
    (7, "There is not enough memory available for this task.  Quit one or more applications to increase available memory, and then try again."),
    (8, "This function is not supported.  Use the Capabilities function to determine which functions and messages the driver supports."),
    (9, "An error number was specified that is not defined in the system."),
    (10, "An invalid flag was passed to a system function."),
    (11, "An invalid parameter was passed to a system function."),
    (12, "Handle being used simultaneously on another thread (eg callback)."),
    (13, "Specified alias not found in WIN.INI."),
    (14, "The registry database is corrupt."),
    (15, "The specified registry key was not found."),
    (16, "The registry could not be opened or could not be read."),
    (17, "The registry could not be written to."),
    (18, "The specified registry key could not be deleted."),
    (19, "The specified registry key value could not be found."),
    (20, "The driver did not generate a valid OPEN callback."),
    (32, "The specified format is not supported or cannot be translated.  Use the Capabilities function to determine the supported formats."),
    (33, "Cannot perform this operation while media data is still playing.  Reset the device, or wait until the data is finished playing."),
    (34, "The wave header was not prepared.  Use the Prepare function to prepare the header, and then try again."),
    (35, "Cannot open the device without using the WAVE_ALLOWSYNC flag.  Use the flag, and then try again."),
];

/// 文の字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chars {
    /// 1 バイトずつ。
    Ansi,
    /// UTF-16。
    Wide,
}

/// 番号の文。
///
/// # 契約
/// - 拒む: 文の無い番号なら `None`
/// - 後: 番号の文 @test(sake::guests wavetext::the_default_host_matches_windows)
fn text_of(error: u32) -> Option<&'static str> {
    TEXTS.iter().find(|(code, _)| *code == error).map(|(_, text)| *text)
}

/// 長さ `len` の文のうち、`room` 文字の入れ物の初めの、終わりの 0 の前に残す長さ。
///
/// # 契約
/// - 後: `len` と `room` - 1 (0 なら 0) の短い方 @kani(wave_text_keeps)
fn kept(len: usize, room: u32) -> usize {
    host_len(room).saturating_sub(1).min(len)
}

/// 文 `message` を `room` 文字の入れ物へ写すバイトの列。
///
/// # 契約
/// - 後: 文の先頭の `room` - 1 文字までと 0 を、`chars` の文字で並べたもの @test(sake::guests wavetext::the_default_host_matches_windows) @test(sake::guests mcierror::the_default_host_matches_windows) @test(sake::guests waveinfo::the_default_host_matches_windows)
fn clipped(message: &str, room: u32, chars: Chars) -> Vec<u8> {
    let mut text = message.as_bytes().to_vec();
    text.truncate(kept(message.len(), room));
    text.push(0);
    match chars {
        Chars::Ansi => text,
        Chars::Wide => text.into_iter().flat_map(|byte| u16::from(byte).to_le_bytes()).collect(),
    }
}

/// waveOutGetErrorTextA/W の借りる状態。
pub struct Texts<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// このプロセスで waveOut の装置を数えた (文を読んだ) ことがあるか。
    pub counted: &'a mut bool,
    /// 次の HWAVEOUT の番号 (装置を開いたことが無ければ 0)。
    pub next: u32,
}

/// waveOutGetErrorTextA/W の処理。
fn wave_error_text(Texts { mut guest, counted, next }: Texts<'_>, (error, text, size): (ErrorCode, Va, DataLength), chars: Chars) -> Result<Answer, Halt> {
    if size.0 == 0 {
        return Ok(Answer::new(MMSYSERR_NOERROR));
    }
    if text.get() == 0 {
        return Ok(Answer::new(MMSYSERR_INVALPARAM));
    }
    let (message, result) = match text_of(error.0) {
        Some(message) => (message, MMSYSERR_NOERROR),
        None => ("", MMSYSERR_BADERRNUM),
    };
    guest.write(text, &clipped(message, size.0, chars))?;
    // Windows は waveOut の側の初めての利用 (装置を数えるのと同じ) で最後のエラーを 0 にする (guest/mcierrorw.golden・guest/waveinfo.golden)。
    let first = result == MMSYSERR_NOERROR && first_count(counted, next);
    Ok(Answer { error: first.then_some(WinError::SUCCESS), ..Answer::new(result) })
}

/// waveOutGetErrorTextA。
///
/// # 契約
/// - 後: 大きさ 0 は (NULL のバッファでも) 何も書かず MMSYSERR_NOERROR、NULL のバッファは MMSYSERR_INVALPARAM、文の無い番号は空の文 (0 だけ) を書いて MMSYSERR_BADERRNUM。他は文を大きさ - 1 文字まで切り詰めて 0 で終えて書き、MMSYSERR_NOERROR (装置を数えても開いてもいないプロセスの初めての成功は最後のエラーを 0 にする) @test(prop_texts_are_cut_to_the_room) @test(sake::guests wavetext::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けなければ [`Halt::Fault`]。
pub fn wave_out_get_error_text_a(texts: Texts<'_>, args: (ErrorCode, Va, DataLength)) -> Result<Answer, Halt> {
    wave_error_text(texts, args, Chars::Ansi)
}

/// waveOutGetErrorTextW。
///
/// # 契約
/// - 後: [`wave_out_get_error_text_a`] の UTF-16 の文 @test(prop_texts_are_cut_to_the_room) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けなければ [`Halt::Fault`]。
pub fn wave_out_get_error_text_w(texts: Texts<'_>, args: (ErrorCode, Va, DataLength)) -> Result<Answer, Halt> {
    wave_error_text(texts, args, Chars::Wide)
}

/// mciGetErrorStringA の番号 `error` の文。
///
/// # 契約
/// - 拒む: 文の無い番号なら `None`
/// - 後: 上の 16 ビットが 0 なら番号の文 (waveOutGetErrorTextA の文と [`MCI_TEXTS`])、他は駆動の側の閉じた装置の文 @test(sake::guests mcierror::the_default_host_matches_windows)
fn mci_text_of(error: u32) -> Option<&'static str> {
    let code = table_code(error);
    text_of(code).or_else(|| MCI_TEXTS.iter().find(|(known, _)| *known == code).map(|(_, text)| *text))
}

/// 文の無い番号 `error` の後の最後のエラー。Windows は文を 16 個ずつの束の資源に置くので、束が無ければ資源が見つからない。
///
/// # 契約
/// - 後: 同じ束 (下の 4 ビットの他が同じ番号) に文のある番号が無ければ ERROR_RESOURCE_NAME_NOT_FOUND、あれば `None` (最後のエラーを変えない) @test(sake::guests mcierror::the_default_host_matches_windows)
fn missing_error(error: u32) -> Option<WinError> {
    let bundle = Bundle::of(error);
    if TEXTS.iter().chain(&MCI_TEXTS).any(|(code, _)| Bundle::of(*code) == bundle) { None } else { Some(WinError::RESOURCE_NAME_NOT_FOUND) }
}

/// 文 `message` を大きさ `size` の入れ物へ写すバイトの列。
///
/// # 契約
/// - 後: 大きさ 0 なら終わりの 0 の無い文の全体 (Windows は入れ物の大きさを調べない)、他は大きさ - 1 バイトまでの文と 0 @test(sake::guests mcierror::the_default_host_matches_windows)
fn mci_bytes(message: &str, size: u32) -> Vec<u8> {
    if size == 0 { message.as_bytes().to_vec() } else { clipped(message, size, Chars::Ansi) }
}

/// mciGetErrorStringA。
///
/// # 契約
/// - 後: NULL の入れ物は (最後のエラーを変えずに) FALSE。文のある番号は [`mci_bytes`] を書いて TRUE (最後のエラーは変えない) で、大きさ 1 なら 0 だけを書いて FALSE。文の無い番号は大きさに依らず 0 だけを書いて FALSE、最後のエラーは [`missing_error`] @test(prop_texts_are_cut_to_the_room) @test(sake::guests mcierror::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けなければ [`Halt::Fault`]。
pub fn mci_get_error_string_a(mut guest: Guest<'_>, (error, text, size): (ErrorCode, Va, DataLength)) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    let found = mci_text_of(error.0);
    let bytes = match found {
        Some(message) => mci_bytes(message, size.0),
        None => vec![0],
    };
    guest.write(text, &bytes)?;
    Ok(match found {
        Some(_) => Answer::new(if size.0 == 1 { FALSE } else { TRUE }),
        None => match missing_error(error.0) {
            Some(missing) => Answer::fail(missing, FALSE),
            None => Answer::new(FALSE),
        },
    })
}

/// mciGetErrorStringW。
///
/// # 契約
/// - 拒む: NULL の入れ物、2 より小さい大きさ、文の無い番号 (測っていない)
/// - 後: 文を大きさ - 1 文字まで切り詰めて 0 で終えて UTF-16 で書き、TRUE (最後のエラーは変えない) @test(prop_texts_are_cut_to_the_room) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]、書けなければ [`Halt::Fault`]。
pub fn mci_get_error_string_w(mut guest: Guest<'_>, (error, text, size): (ErrorCode, Va, DataLength)) -> Result<Answer, Halt> {
    let message = mci_text_of(error.0).filter(|_| text.get() != 0 && size.0 >= 2).ok_or(Halt::Refused(TextCase::UnmeasuredMciText.into()))?;
    guest.write(text, &clipped(message, size.0, Chars::Wide))?;
    Ok(Answer::new(TRUE))
}
