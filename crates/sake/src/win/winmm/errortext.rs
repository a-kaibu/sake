//! waveOut のエラーの文: waveOutGetErrorTextA。
//!
//! 文は Windows 実機 (英語の版) の winmm が返すもの (guest/wavetext.golden)。SDL 1.2 は waveOutOpen などが
//! 失敗すると、この文を SDL_SetError に渡す。

use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::{Reply, access_violation};

use super::Winmm;

/// エラーの文の関数。
pub static APIS: [Api; 1] = [
    api!(Winmm, "waveOutGetErrorTextA", wave_out_get_error_text_a),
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

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 大きさ 0 は (NULL のバッファでも) 何も書かず MMSYSERR_NOERROR、NULL のバッファは MMSYSERR_INVALPARAM、文の無い番号は空の文 (0 だけ) を書いて MMSYSERR_BADERRNUM。他は文を大きさ - 1 バイトまで切り詰めて 0 で終えて書き、MMSYSERR_NOERROR。書けなければ access violation @test(sake::guests wavetext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32)) -> Result<Reply, End>)]
fn wave_out_get_error_text_a(ctx: &mut Ctx<'_, '_, Winmm>, (error, text, size): (u32, Va, u32)) -> Result<Reply, End> {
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
    let keep = usize::try_from(size.saturating_sub(1)).unwrap_or(usize::MAX).min(message.len());
    let mut bytes = message.as_bytes().get(..keep).unwrap_or_default().to_vec();
    bytes.push(0);
    let eip = ctx.at().eip;
    let (_, core, env) = ctx.parts();
    if let Err(fault) = abi::write_bytes(core.process, env, text, &bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(eip, fault)));
    }
    Ok(Reply::Return(result))
}
