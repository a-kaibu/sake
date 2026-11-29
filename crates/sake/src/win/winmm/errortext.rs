//! waveOut のエラーの文: waveOutGetErrorTextA。
//!
//! 文は Windows 実機 (英語の版) の winmm が返すもの (guest/wavetext.golden)。SDL 1.2 は waveOutOpen などが
//! 失敗すると、この文を SDL_SetError に渡す。

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, api};
use crate::win::{Env, Reply, Windows, access_violation};

/// エラーの文の関数。
pub static APIS: [Api; 1] = [
    api!("winmm", "waveOutGetErrorTextA", wave_out_get_error_text_a, 3),
];

/// MMSYSERR_NOERROR・MMSYSERR_BADERRNUM・MMSYSERR_INVALPARAM。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADERRNUM: u32 = 9;
const MMSYSERR_INVALPARAM: u32 = 11;

/// 番号ごとの文 (MMSYSERR_* と WAVERR_*)。
const TEXTS: [(u32, &str); 16] = [
    (0, "The specified command was carried out."),
    (1, "Undefined external error."),
    (2, "A device ID has been used that is out of range for your system."),
    (3, "The driver was not enabled."),
    (4, "The specified device is already in use. Wait until it is free, and then try again."),
    (5, "The specified device handle is invalid."),
    (6, "There is no driver installed on your system!"),
    (7, "Not enough memory available for this task. Quit one or more applications to increase available memory, and then try again."),
    (8, "This function is not supported. Use the Capabilities function to determine which functions and messages the driver supports."),
    (9, "An error number was specified that is not defined in the system."),
    (10, "An invalid flag was passed to a system function."),
    (11, "An invalid parameter was passed to a system function."),
    (32, "The specified format is not supported or cannot be translated. Use the Capabilities function to determine the supported formats"),
    (33, "Cannot perform this operation while media data is still playing. Reset the device, or wait until the data is finished playing."),
    (34, "The wave header was not prepared. Use the Prepare function to prepare the header, and then try again."),
    (35, "Cannot open the device without using the WAVE_ALLOWSYNC flag. Use the flag, and then try again."),
];

/// 番号の文。
///
/// # 契約
/// - 前: なし
/// - 拒む: 文の無い番号なら `None`
/// - 後: 番号の文 @test(the_default_host_matches_windows)
fn text_of(error: u32) -> Option<&'static str> {
    TEXTS.iter().find(|(code, _)| *code == error).map(|(_, text)| *text)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: NULL のバッファは MMSYSERR_INVALPARAM、大きさ 0 は何も書かず MMSYSERR_NOERROR、文の無い番号は何も書かず MMSYSERR_BADERRNUM。他は文を大きさ - 1 バイトまで切り詰めて 0 で終えて書き、MMSYSERR_NOERROR。書けなければ access violation @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn wave_out_get_error_text_a(win: &mut Windows, env: &mut Env<'_>, at: At, [error, text, size]: [u32; 3]) -> Result<Reply, End> {
    if text == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    if size == 0 {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    let Some(message) = text_of(error) else { return Ok(Reply::Return(MMSYSERR_BADERRNUM)) };
    let keep = usize::try_from(size.saturating_sub(1)).unwrap_or(usize::MAX).min(message.len());
    let mut bytes = message.as_bytes().get(..keep).unwrap_or_default().to_vec();
    bytes.push(0);
    if let Err(fault) = env.mem(win.process, |mem| mem.write(Va::new(text), &bytes))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
