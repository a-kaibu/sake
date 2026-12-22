//! winmm の MCI の文字列の命令 (`mciSendStringA`)。
//!
//! sake は MCI の装置を開かない。開いていない別名への stop・close・status は、Windows 実機と同じく
//! MCIERR_INVALID_DEVICE_NAME を返し、答えの入れ物があれば初めのバイトだけを 0 にする。プロセスで初めての
//! MCI の呼び出しだけが最後のエラーを 0 にする (guest/mcistring.golden)。装置の種類の名前 (cdaudio など) は
//! Windows が開かずに使える装置を指すので、測るまで扱わない。

use crate::win::cases::WinmmCase;
use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::folders::read_name;
use crate::win::Reply;

use super::Winmm;

/// 実装している MCI の関数。
pub static APIS: [Api; 1] = [
    api!(Winmm, "mciSendStringA", mci_send_string_a, loads Unmeasured),
];

/// 開いていない別名 (MCIERR_INVALID_DEVICE_NAME)。
pub(super) const MCIERR_INVALID_DEVICE_NAME: u32 = 263;
/// 測った命令と、その後に続けてよい語の並び。
const COMMANDS: [(&str, &[&[&str]]); 3] = [("stop", &[&[], &["wait"]]), ("close", &[&[], &["wait"]]), ("status", &[&["mode"], &["mode", "wait"]])];
/// 開かずに使える装置の種類と、全ての装置 (all)。
pub(super) const DEVICE_TYPES: [&str; 14] =
    ["all", "cdaudio", "waveaudio", "sequencer", "avivideo", "mpegvideo", "videodisc", "vcr", "overlay", "scanner", "digitalvideo", "dat", "other", "mmmovie"];

/// プロセスの MCI の状態。
#[derive(Debug, Default)]
pub struct Mci {
    /// MCI を一度でも呼んだ (初めての呼び出しだけが最後のエラーを 0 にする)。
    pub(super) used: bool,
}

/// # 契約
/// - 拒む: NULL か読めないか MAX_PATH を超える命令、通知のウィンドウ、測っていない命令や語、装置の種類の名前、大きさ 0 の答えの入れ物、書けない答えの入れ物は `Unsupported`
/// - 後: 開いていない別名への stop・close・status は MCIERR_INVALID_DEVICE_NAME。答えの入れ物があれば初めのバイトを 0 にする。プロセスで初めての呼び出しだけが最後のエラーを 0 にする @test(sake::guests mcistring::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32, u32)) -> Result<Reply, End>)]
fn mci_send_string_a(ctx: &mut Ctx<'_, '_, Winmm>, (command, answer, size, callback): (u32, Va, u32, u32)) -> Result<Reply, End> {
    const API: &str = "mciSendStringA";
    if callback != 0 {
        return Err(unsupported(API, WinmmCase::NotifyWindow));
    }
    let at = ctx.at();
    let (winmm, core, env) = ctx.parts();
    let text = match read_name(core.process, env, at, API, command)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let text = String::from_utf8(text).map_err(|_| unsupported(API, WinmmCase::NonAsciiCommand))?;
    let words: Vec<&str> = text.split(' ').collect();
    let (Some(verb), Some(name)) = (words.first(), words.get(1)) else { return Err(unsupported(API, WinmmCase::CommandWithoutDevice)) };
    let rest = words.get(2..).unwrap_or(&[]);
    let Some((_, tails)) = COMMANDS.iter().find(|(known, _)| known == verb) else { return Err(unsupported(API, WinmmCase::UnmeasuredMciCommand)) };
    if !tails.contains(&rest) {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciWord));
    }
    if DEVICE_TYPES.contains(name) || name.is_empty() {
        return Err(unsupported(API, WinmmCase::DeviceTypeOrEmptyName));
    }
    if answer.get() != 0 {
        if size == 0 {
            return Err(unsupported(API, WinmmCase::ZeroAnswerBuffer));
        }
        if abi::write_bytes(core.process, env, answer, &[0]).or_fault()?.is_err() {
            return Err(unsupported(API, WinmmCase::UnwritableAnswerBuffer));
        }
    }
    if !winmm.mci.used {
        winmm.mci.used = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(MCIERR_INVALID_DEVICE_NAME))
}
