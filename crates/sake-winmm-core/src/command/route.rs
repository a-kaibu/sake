//! 構造体の命令 (mciSendCommandA・mciSendCommandW) を、どの装置へ回すか。
//!
//! 規則は Windows 実機 (guest/mcistop.golden・mciwave.golden)。調べる順は、MCI_OPEN、全ての装置の番号、WAVE の装置、動画の装置。

use sake_kernel32_core::files::chars::Chars;
use sake_winapi::step::Halt;

use super::{MCI_CLOSE, MCI_OPEN, MCI_STOP, refused};
use crate::code::Code;
use crate::mci::{ALL_DEVICES, MciCase};
use crate::route::Devices;
use crate::table::Movies;

#[cfg(test)]
mod tests;

/// 閉じた動画の装置への MCI_STOP の答え。
const CLOSED_DEVICE: u32 = 0x0112;

/// 呼び出しの装置の番号と命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// 装置の番号。
    pub id: u32,
    /// 命令の番号 (uMsg)。
    pub message: u32,
    /// 関数の文字の形。
    pub chars: Chars,
}

/// 命令の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// 装置を開く (MCI_OPEN)。
    Open,
    /// 開いている WAVE の装置への命令。
    Wave,
    /// 開いている動画の装置への命令。
    Movie,
    /// この値を答える。最後のエラーは変えない。
    Answer(u32),
}

/// 呼び出し `call` の行き先。`devices` の表は WAVE の装置。
///
/// # 契約
/// - 拒む: 全ての装置の番号、別のスレッドが開いた WAVE の装置、W 版の動画の命令、閉じた動画の装置への測っていない命令
/// - 後: MCI_OPEN は開く。開いていない番号は MCIERR_INVALID_DEVICE_ID。閉じた動画の装置の番号は、MCI_STOP が 0x112、MCI_CLOSE が MCIERR_INVALID_DEVICE_ID @test(prop_commands_reach_their_device) @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない命令。
pub fn route(devices: &Devices<'_>, movies: &Movies, Call { id, message, chars }: Call) -> Result<Route, Halt> {
    if message == MCI_OPEN {
        return Ok(Route::Open);
    }
    if id == ALL_DEVICES {
        return Err(refused(MciCase::UnmeasuredMciDevice));
    }
    match devices.waves.owned().into_iter().find(|(open, _)| *open == id) {
        Some((_, owner)) if owner == Some(devices.thread) => return Ok(Route::Wave),
        Some(_) => return Err(refused(MciCase::MciOfOtherThread)),
        None => {}
    }
    if !movies.knows(id) {
        return Ok(Route::Answer(Code::InvalidDeviceId.word()));
    }
    if chars == Chars::Wide {
        return Err(refused(MciCase::WideMovieCommand));
    }
    if movies.player.as_ref().is_some_and(|player| player.id == id) {
        return Ok(Route::Movie);
    }
    match message {
        MCI_STOP => Ok(Route::Answer(CLOSED_DEVICE)),
        MCI_CLOSE => Ok(Route::Answer(Code::InvalidDeviceId.word())),
        _ => Err(refused(MciCase::UnmeasuredMciDevice)),
    }
}
