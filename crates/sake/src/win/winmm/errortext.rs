//! waveOut と MCI のエラーの文: waveOutGetErrorTextA/W・mciGetErrorStringA/W。
//!
//! 文は Windows 実機 (英語の版) の winmm が返すもの (guest/wavetext.golden)。SDL 1.2 は waveOutOpen などが
//! 失敗すると、この文を SDL_SetError に渡す。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::Reply;
use crate::win::error::WinError;
use crate::win::kernel32::folders::Chars;

use super::Winmm;
use super::mcitext::MCI_TEXTS;

/// エラーの文の関数。
pub static APIS: [Api; 4] = [
    api!(Winmm, "mciGetErrorStringA", mci_get_error_string_a, loads Unmeasured),
    api!(Winmm, "mciGetErrorStringW", mci_get_error_string_w, loads Unmeasured),
    api!(Winmm, "waveOutGetErrorTextA", wave_out_get_error_text_a, loads Unmeasured),
    api!(Winmm, "waveOutGetErrorTextW", wave_out_get_error_text_w, loads Unmeasured),
];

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

/// 番号の文。
///
/// # 契約
/// - 拒む: 文の無い番号なら `None`
/// - 後: 番号の文 @test(sake::guests wavetext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Option<&str>)]
fn text_of(error: u32) -> Option<&'static str> {
    TEXTS.iter().find(|(code, _)| *code == error).map(|(_, text)| *text)
}

/// 長さ `len` の文のうち、`room` 文字の入れ物の初めの、終わりの 0 の前に残す長さ。
///
/// # 契約
/// - 後: `len` と `room` - 1 (0 なら 0) の短い方 @kani(wave_text_keeps)
///
/// 篩型で絞らない: 大きさはどの値でも (短い方を取るだけ)
#[flux_rs::spec(fn(usize, u32) -> usize)]
pub(super) fn kept(len: usize, room: u32) -> usize {
    host_len(room).saturating_sub(1).min(len)
}

/// 文 `message` を `room` 文字の入れ物へ写すバイトの列。
///
/// # 契約
/// - 後: 文の先頭の `room` - 1 文字までと 0 を、`chars` の文字で並べたもの @test(sake::guests wavetext::the_default_host_matches_windows) @test(sake::guests mcierror::the_default_host_matches_windows) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (短い方を取るだけ)
#[flux_rs::spec(fn(&str, u32, Chars) -> Vec<u8>)]
fn clipped(message: &str, room: u32, chars: Chars) -> Vec<u8> {
    let mut text = message.as_bytes().to_vec();
    text.truncate(kept(message.len(), room));
    text.push(0);
    match chars {
        Chars::Ansi => text,
        Chars::Wide => text.into_iter().flat_map(|byte| u16::from(byte).to_le_bytes()).collect(),
    }
}

/// waveOutGetErrorTextA/W の処理。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 大きさ 0 は (NULL のバッファでも) 何も書かず MMSYSERR_NOERROR、NULL のバッファは MMSYSERR_INVALPARAM、文の無い番号は空の文 (0 だけ) を書いて MMSYSERR_BADERRNUM。他は文を大きさ - 1 文字まで切り詰めて 0 で終えて書き、MMSYSERR_NOERROR。書けなければ access violation @test(sake::guests wavetext::the_default_host_matches_windows) @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32), Chars) -> Result<Reply, End>)]
fn wave_error_text(ctx: &mut Ctx<'_, '_, Winmm>, (error, text, size): (u32, Va, u32), chars: Chars) -> Result<Reply, End> {
    if size == 0 {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    if text.get() == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    let (message, result) = match text_of(error) {
        Some(message) => (message, MMSYSERR_NOERROR),
        None => ("", MMSYSERR_BADERRNUM),
    };
    if let Err(reply) = ctx.write_or_raise(text, &clipped(message, size, chars))? {
        return Ok(reply);
    }
    Ok(Reply::Return(result))
}

/// # 契約
/// - 拒む: [`wave_error_text`] の拒むもの
/// - 後: [`wave_error_text`] の バイト の文 @test(sake::guests wavetext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32)) -> Result<Reply, End>)]
fn wave_out_get_error_text_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (u32, Va, u32)) -> Result<Reply, End> {
    wave_error_text(ctx, args, Chars::Ansi)
}

/// # 契約
/// - 拒む: [`wave_error_text`] の拒むもの
/// - 後: [`wave_error_text`] の UTF-16 の文 @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32)) -> Result<Reply, End>)]
fn wave_out_get_error_text_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (u32, Va, u32)) -> Result<Reply, End> {
    wave_error_text(ctx, args, Chars::Wide)
}

/// 開いている MCI の装置の番号 (上の 16 ビット) が付いた番号の文 (MCIERR_DRIVER_INTERNAL の 0x116)。sake に開いた MCI の装置は無いので、
/// 番号の装置の駆動の側は文を答えない (guest/mcierror.golden の device)。
const DRIVER_CLOSED: u32 = 0x116;

/// 番号 `error` の文を引く番号。
///
/// # 契約
/// - 後: 上の 16 ビットが 0 なら番号そのもの、他は [`DRIVER_CLOSED`] @kani(mci_error_codes_stay_in_the_table)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn mci_code(error: u32) -> u32 {
    if error >> 16 == 0 { error } else { DRIVER_CLOSED }
}

/// mciGetErrorStringA の番号 `error` の文。
///
/// # 契約
/// - 拒む: 文の無い番号なら `None`
/// - 後: 上の 16 ビットが 0 なら番号の文 (waveOutGetErrorTextA の文と [`MCI_TEXTS`])、他は駆動の側の閉じた装置の文 @test(sake::guests mcierror::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&str>)]
fn mci_text_of(error: u32) -> Option<&'static str> {
    let code = mci_code(error);
    text_of(code).or_else(|| MCI_TEXTS.iter().find(|(known, _)| *known == code).map(|(_, text)| *text))
}

/// 文の無い番号 `error` の後の最後のエラー。Windows は文を 16 個ずつの束の資源に置くので、束が無ければ資源が見つからない。
///
/// # 契約
/// - 拒む: なし
/// - 後: 同じ束 (下の 4 ビットの他が同じ番号) に文のある番号が無ければ ERROR_RESOURCE_NAME_NOT_FOUND、あれば `None` (最後のエラーを変えない) @test(sake::guests mcierror::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<WinError>)]
fn missing_error(error: u32) -> Option<WinError> {
    let bundle = error >> 4;
    if TEXTS.iter().chain(&MCI_TEXTS).any(|(code, _)| *code >> 4 == bundle) { None } else { Some(WinError::RESOURCE_NAME_NOT_FOUND) }
}

/// 文 `message` を大きさ `size` の入れ物へ写すバイトの列。
///
/// # 契約
/// - 後: 大きさ 0 なら終わりの 0 の無い文の全体 (Windows は入れ物の大きさを調べない)、他は大きさ - 1 バイトまでの文と 0 @test(sake::guests mcierror::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (短い方を取るだけ)
#[flux_rs::spec(fn(&str, u32) -> Vec<u8>)]
fn mci_bytes(message: &str, size: u32) -> Vec<u8> {
    if size == 0 { message.as_bytes().to_vec() } else { clipped(message, size, Chars::Ansi) }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: NULL の入れ物は (最後のエラーを変えずに) FALSE。文のある番号は [`mci_bytes`] を書いて TRUE (最後のエラーは変えない) で、大きさ 1 なら 0 だけを書いて FALSE。文の無い番号は大きさに依らず 0 だけを書いて FALSE、最後のエラーは [`missing_error`]。書けなければ access violation @test(sake::guests mcierror::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32)) -> Result<Reply, End>)]
fn mci_get_error_string_a(ctx: &mut Ctx<'_, '_, Winmm>, (error, text, size): (u32, Va, u32)) -> Result<Reply, End> {
    if text.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let found = mci_text_of(error);
    let bytes = found.map_or_else(|| vec![0], |message| mci_bytes(message, size));
    if let Err(reply) = ctx.write_or_raise(text, &bytes)? {
        return Ok(reply);
    }
    match found {
        Some(_) => Ok(Reply::Return(if size == 1 { FALSE } else { TRUE })),
        None => match missing_error(error) {
            Some(missing) => ctx.fail(missing, FALSE),
            None => Ok(Reply::Return(FALSE)),
        },
    }
}

/// # 契約
/// - 拒む: NULL の入れ物、2 より小さい大きさ、文の無い番号 (測っていない) は `Unsupported`、kome の失敗なら `End`
/// - 後: 文を大きさ - 1 文字まで切り詰めて 0 で終えて UTF-16 で書き、TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32)) -> Result<Reply, End>)]
fn mci_get_error_string_w(ctx: &mut Ctx<'_, '_, Winmm>, (error, text, size): (u32, Va, u32)) -> Result<Reply, End> {
    let message = mci_text_of(error).filter(|_| text.get() != 0 && size >= 2).ok_or(unsupported("mciGetErrorStringW", WinmmCase::UnmeasuredMciText))?;
    match ctx.write_or_raise(text, &clipped(message, size, Chars::Wide))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}
