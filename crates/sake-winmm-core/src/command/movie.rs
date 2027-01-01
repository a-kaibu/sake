//! 開いている動画の装置への、構造体の命令 (mciSendCommandA) の読み方。
//!
//! 規則は Windows 実機 (guest/mcistop.golden・mcipause.golden・mcivideo.golden・mciset.golden)。命令の引数を読み、旗を
//! 調べるまでは装置に触れない。

use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{FROM, ITEM, MCI_CLOSE, MCI_GETDEVCAPS, MCI_PAUSE, MCI_PLAY, MCI_RESUME, MCI_SET, MCI_STATUS, MCI_STOP, Message, NOTIFY, SET_FORMAT, refused};
use crate::code::Code;
use crate::flags::WAIT;
use crate::mci::MciCase;
use crate::mciparams::{CAPABILITY, GENERIC, PLAY, Params, RECTANGLE, SET, STATUS, WINDOW};
use crate::movie::motion::Replay;
use crate::movie::query::{Asked, TimeFormat, asks_a_rectangle};

#[cfg(test)]
mod tests;

/// MCI_WINDOW。
const MCI_WINDOW: u32 = 0x0841;
/// MCI_PUT。
const MCI_PUT: u32 = 0x0842;
/// MCI_WHERE。
const MCI_WHERE: u32 = 0x0843;
/// MCI_DGV_WINDOW_HWND | MCI_DGV_WINDOW_STATE | MCI_DGV_WINDOW_ENABLE_STRETCH。
const WINDOW_FLAGS: u32 = 0x0015_0000;
/// MCI_DGV_RECT | MCI_DGV_PUT_DESTINATION。
const PUT_FLAGS: u32 = 0x0005_0000;

/// 動画の装置にすること。`notify` は知らせを求めたウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovieCommand {
    /// 閉じる。
    Close,
    /// 再生する。
    Play {
        /// 旗。
        asked: Replay,
        /// 知らせのウィンドウ (MCI_NOTIFY が無くても構造体の語)。
        callback: Hwnd,
    },
    /// 止める。
    Stop {
        /// 知らせ。
        notify: Option<Hwnd>,
    },
    /// 一時停止する。
    Pause {
        /// 知らせ。
        notify: Option<Hwnd>,
    },
    /// 続きを再生する。
    Resume {
        /// 知らせ。
        notify: Option<Hwnd>,
    },
    /// 状態の項目の値を構造体に書く。
    Status(u32),
    /// 時間の単位を変える。
    SetFormat {
        /// 単位。
        format: TimeFormat,
        /// 知らせ。
        notify: Option<Hwnd>,
    },
    /// 能力の項目の値を構造体に書く。
    Capability(u32),
    /// 映像の長方形を構造体に書く。
    Where,
    /// 映すウィンドウを決める。
    Window(Hwnd),
    /// 動画を置く長方形 (左・上・幅・高さ) を決める。
    Put([u32; 4]),
}

/// 番号と旗 `message` の構造体の命令を読む。
///
/// # 契約
/// - 拒む: 測っていない命令・旗と、読めない構造体
/// - 後: 装置にすること。装置に無い単位の MCI_SET と旗の無い MCI_SET は MCIERR_UNSUPPORTED_FUNCTION、旗の無い MCI_WHERE は
///   MCIERR_MISSING_PARAMETER @test(prop_movie_commands_follow_their_flags) @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mciset::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない構造体か、扱わない命令。
pub fn movie_command(guest: &mut Guest<'_>, params: Params, Message { number, flags }: Message) -> Result<Result<MovieCommand, Code>, Halt> {
    let bad_flags = || refused(MciCase::UnmeasuredMciFlags);
    Ok(Ok(match number {
        MCI_CLOSE if flags == 0 || flags == WAIT => MovieCommand::Close,
        MCI_PLAY => {
            let [callback, from, _] = params.read::<3>(guest, &PLAY)?;
            if flags & !(NOTIFY | FROM) != 0 || (flags & FROM != 0 && from != 0) {
                return Err(bad_flags());
            }
            MovieCommand::Play { asked: Replay { from: flags & FROM != 0, notify: flags & NOTIFY != 0 }, callback: Hwnd(callback) }
        }
        MCI_STOP => {
            let [callback] = params.read::<1>(guest, &GENERIC)?;
            if flags != NOTIFY && flags != WAIT {
                return Err(bad_flags());
            }
            MovieCommand::Stop { notify: (flags == NOTIFY).then_some(Hwnd(callback)) }
        }
        MCI_PAUSE => MovieCommand::Pause { notify: transport(guest, params, flags)? },
        MCI_RESUME => MovieCommand::Resume { notify: transport(guest, params, flags)? },
        MCI_STATUS => {
            let [_, _, item, _] = params.read::<4>(guest, &STATUS)?;
            if flags != ITEM {
                return Err(bad_flags());
            }
            MovieCommand::Status(item)
        }
        MCI_SET => return set(guest, params, flags),
        MCI_GETDEVCAPS => {
            let [_, _, item] = params.read::<3>(guest, &CAPABILITY)?;
            if flags != ITEM {
                return Err(bad_flags());
            }
            MovieCommand::Capability(item)
        }
        MCI_WHERE if flags == 0 => return Ok(Err(Code::MissingParameter)),
        MCI_WHERE if asks_a_rectangle(flags) => MovieCommand::Where,
        MCI_WHERE => return Err(bad_flags()),
        MCI_WINDOW => {
            let [_, target, show, _] = params.read::<4>(guest, &WINDOW)?;
            if flags != WINDOW_FLAGS || show != 0 {
                return Err(bad_flags());
            }
            MovieCommand::Window(Hwnd(target))
        }
        MCI_PUT => {
            let [_, left, top, width, height] = params.read::<5>(guest, &RECTANGLE)?;
            if flags != PUT_FLAGS {
                return Err(bad_flags());
            }
            MovieCommand::Put([left, top, width, height])
        }
        _ => return Err(refused(MciCase::UnmeasuredMciCommand)),
    }))
}

/// MCI_PAUSE と MCI_RESUME の知らせ。旗は MCI_NOTIFY か MCI_WAIT の一つまで。
fn transport(guest: &mut Guest<'_>, params: Params, flags: u32) -> Result<Option<Hwnd>, Halt> {
    let [callback] = params.read::<1>(guest, &GENERIC)?;
    if flags & !(NOTIFY | WAIT) != 0 || flags == NOTIFY | WAIT {
        return Err(refused(MciCase::UnmeasuredMciFlags));
    }
    Ok((flags & NOTIFY != 0).then_some(Hwnd(callback)))
}

/// MCI_SET の時間の単位。
fn set(guest: &mut Guest<'_>, params: Params, flags: u32) -> Result<Result<MovieCommand, Code>, Halt> {
    if flags == 0 || flags == WAIT {
        return Ok(Err(Code::UnsupportedFunction));
    }
    if flags & !(NOTIFY | WAIT) != SET_FORMAT || flags & (NOTIFY | WAIT) == NOTIFY | WAIT {
        return Err(refused(MciCase::UnmeasuredMciFlags));
    }
    let [callback, value] = params.read::<2>(guest, &SET)?;
    match TimeFormat::of(value) {
        Asked::Answer(format) => Ok(Ok(MovieCommand::SetFormat { format, notify: (flags & NOTIFY != 0).then_some(Hwnd(callback)) })),
        Asked::Unsupported => Ok(Err(Code::UnsupportedFunction)),
        Asked::Unmeasured => Err(refused(MciCase::UnmeasuredMciFlags)),
    }
}
