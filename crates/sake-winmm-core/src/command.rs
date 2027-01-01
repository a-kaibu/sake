//! 開いている WAVE の装置への、構造体の命令 (mciSendCommandA・mciSendCommandW) の読み方。
//!
//! 規則は Windows 実機 (guest/mciwave.golden)。番号が命令の範囲の外なら MCIERR_UNRECOGNIZED_COMMAND で、命令ごとに受ける旗が
//! 違い、その他の旗は扱わない。知らせのウィンドウは命令の引数より先に読む。

use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::code::Code;
use crate::flags::{WAIT, without_wait};
use crate::mci::MciCase;
use crate::mciparams::{CAPABILITY, GENERIC, PLAY, Params, SEEK, SET, STATUS};
use crate::unit::Unit;
use crate::wave::status::capability;
use crate::words::{Goal, Reach, Track};

pub mod movie;
pub mod route;
#[cfg(test)]
mod tests;

/// MCI_OPEN。
const MCI_OPEN: u32 = 0x0803;
/// MCI_CLOSE。
pub const MCI_CLOSE: u32 = 0x0804;
/// MCI_PLAY。
pub const MCI_PLAY: u32 = 0x0806;
/// MCI_SEEK。
const MCI_SEEK: u32 = 0x0807;
/// MCI_STOP。
pub const MCI_STOP: u32 = 0x0808;
/// MCI_PAUSE。
pub const MCI_PAUSE: u32 = 0x0809;
/// MCI_GETDEVCAPS。
pub const MCI_GETDEVCAPS: u32 = 0x080B;
/// MCI_SET。
const MCI_SET: u32 = 0x080D;
/// MCI_STATUS。
pub const MCI_STATUS: u32 = 0x0814;
/// MCI_RESUME。
const MCI_RESUME: u32 = 0x0855;
/// MCI の命令の番号の初めと終わり (MCI_FIRST から、MCI_USER_MESSAGES の前まで)。
const MCI_MESSAGES: std::ops::Range<u32> = 0x0800..0x0C00;
/// 知らない命令と測った番号。
const NOT_A_MESSAGE: u32 = 0x09FF;

/// MCI_NOTIFY。
const NOTIFY: u32 = 0x0001;
/// MCI_FROM。
const FROM: u32 = 0x0004;
/// MCI_TO。
const TO: u32 = 0x0008;
/// MCI_TRACK。
const TRACK: u32 = 0x0010;
/// MCI_SEEK_TO_START。
const SEEK_START: u32 = 0x0100;
/// MCI_SEEK_TO_END。
const SEEK_END: u32 = 0x0200;
/// MCI_STATUS_ITEM・MCI_GETDEVCAPS_ITEM。
const ITEM: u32 = 0x0100;
/// MCI_STATUS_START。
const STATUS_START: u32 = 0x0200;
/// MCI_SET_TIME_FORMAT。
const SET_FORMAT: u32 = 0x0400;

/// 装置にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveCommand {
    /// 鳴らす。
    Play(Reach),
    /// 止める。
    Stop,
    /// 一時停止する。
    Pause,
    /// 続きを鳴らす。
    Resume,
    /// 閉じる。
    Close,
    /// 位置を移る。
    Seek(Goal),
    /// 時の単位を変える。
    SetUnit(Unit),
    /// 状態の項目の番号の値を構造体に書く。
    Status(u32, Track),
    /// 能力の値を構造体に書く。
    Capability(u32),
}

/// 命令の番号と旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    /// 命令の番号 (uMsg)。
    pub number: u32,
    /// 旗 (fdwCommand)。
    pub flags: u32,
}

/// 読んだ命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 装置にすること。
    pub command: WaveCommand,
    /// 終わりまで待つ (MCI_WAIT)。
    pub wait: bool,
    /// 知らせを求めたウィンドウ (MCI_NOTIFY)。
    pub notify: Option<Hwnd>,
}

/// 扱わない訳。
pub(crate) fn refused(case: MciCase) -> Halt {
    Halt::Refused(case.into())
}

/// 命令 `command` の受ける旗。命令の範囲の外の番号は `None`。
fn known(command: u32) -> Result<Option<u32>, Halt> {
    Ok(Some(match command {
        MCI_PLAY => NOTIFY | WAIT | FROM | TO,
        MCI_STOP => NOTIFY | WAIT,
        MCI_CLOSE | MCI_PAUSE | MCI_RESUME => WAIT,
        MCI_SEEK => WAIT | TO | SEEK_START | SEEK_END,
        MCI_GETDEVCAPS => WAIT | ITEM,
        MCI_SET => WAIT | SET_FORMAT,
        MCI_STATUS => WAIT | ITEM | STATUS_START | TRACK,
        NOT_A_MESSAGE => return Ok(None),
        other if !MCI_MESSAGES.contains(&other) => return Ok(None),
        _ => return Err(refused(MciCase::UnmeasuredMciCommand)),
    }))
}

/// 番号と旗 `message` の構造体の命令を読む。
///
/// # 契約
/// - 拒む: 測っていない命令・旗・能力の項目と、読めない構造体
/// - 後: 装置にすること。要る旗が無ければ MCIERR_MISSING_PARAMETER、知らない命令は MCIERR_UNRECOGNIZED_COMMAND、無い単位は
///   MCIERR_BAD_TIME_FORMAT @test(prop_only_the_known_flags_are_accepted) @test(prop_arguments_are_read_from_the_struct) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない構造体か、扱わない命令。
pub fn wave_command(guest: &mut Guest<'_>, params: Params, Message { number: command, flags }: Message) -> Result<Result<Asked, Code>, Halt> {
    let Some(known) = known(command)? else { return Ok(Err(Code::UnrecognizedCommand)) };
    if flags & !known != 0 {
        return Err(refused(MciCase::UnmeasuredMciFlags));
    }
    let notify = if flags & NOTIFY == 0 {
        None
    } else {
        let [callback] = params.read::<1>(guest, &GENERIC)?;
        Some(Hwnd(callback))
    };
    let command = match command {
        MCI_PLAY => Ok(WaveCommand::Play(reach(guest, params, flags)?)),
        MCI_STOP => Ok(WaveCommand::Stop),
        MCI_PAUSE => Ok(WaveCommand::Pause),
        MCI_RESUME => Ok(WaveCommand::Resume),
        MCI_SEEK => goal(guest, params, flags)?.map(WaveCommand::Seek),
        MCI_SET => unit(guest, params, flags)?.map(WaveCommand::SetUnit),
        MCI_GETDEVCAPS | MCI_STATUS if flags & ITEM == 0 => Err(Code::MissingParameter),
        MCI_GETDEVCAPS => {
            let [_, _, item] = params.read::<3>(guest, &CAPABILITY)?;
            Ok(WaveCommand::Capability(capability(item).ok_or(refused(MciCase::UnmeasuredMciFlags))?))
        }
        MCI_STATUS => {
            let [_, _, item] = params.read::<3>(guest, &STATUS)?;
            Ok(WaveCommand::Status(item, track(guest, params, flags)?))
        }
        _ => Ok(WaveCommand::Close),
    };
    Ok(command.map(|command| Asked { command, wait: flags & WAIT != 0, notify }))
}

/// MCI_PLAY の範囲。
fn reach(guest: &mut Guest<'_>, params: Params, flags: u32) -> Result<Reach, Halt> {
    if flags & (FROM | TO) == 0 {
        return Ok(Reach::default());
    }
    let [_, from, to] = params.read::<3>(guest, &PLAY)?;
    Ok(Reach { from: (flags & FROM != 0).then_some(from), to: (flags & TO != 0).then_some(to) })
}

/// MCI_SEEK の行き先。行き先の旗が二つ以上は扱わない。
fn goal(guest: &mut Guest<'_>, params: Params, flags: u32) -> Result<Result<Goal, Code>, Halt> {
    Ok(match without_wait(flags) {
        0 => Err(Code::MissingParameter),
        SEEK_START => Ok(Goal::Start),
        SEEK_END => Ok(Goal::End),
        TO => {
            let [_, to] = params.read::<2>(guest, &SEEK)?;
            Ok(Goal::At(to))
        }
        _ => return Err(refused(MciCase::UnmeasuredMciFlags)),
    })
}

/// MCI_SET の時の単位。
fn unit(guest: &mut Guest<'_>, params: Params, flags: u32) -> Result<Result<Unit, Code>, Halt> {
    if flags & SET_FORMAT == 0 {
        return Ok(Err(Code::MissingParameter));
    }
    let [_, format] = params.read::<2>(guest, &SET)?;
    Ok(Unit::of(format).ok_or(Code::BadTimeFormat))
}

/// MCI_STATUS の対象のトラック。
fn track(guest: &mut Guest<'_>, params: Params, flags: u32) -> Result<Track, Halt> {
    match (flags & TRACK != 0, flags & STATUS_START != 0) {
        (false, false) => Ok(Track::Whole),
        (false, true) => Ok(Track::Start),
        (true, false) => {
            let [_, _, _, number] = params.read::<4>(guest, &STATUS)?;
            Ok(Track::Number(number))
        }
        (true, true) => Err(refused(MciCase::UnmeasuredMciFlags)),
    }
}
