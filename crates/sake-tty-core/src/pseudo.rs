//! 疑似端末一つの状態: 元側 (`/dev/ptmx`) と従属側 (`/dev/pts/N`) の、開き閉じ、読み書き、制御。

use super::output::OUTPUT_LIMIT;
use super::termios::{self, Control, Local};
use super::{Discipline, Signaled, Termios};

mod control;
mod job;
mod transfer;
#[cfg(test)]
mod tests;

/// 読まれていない入力を置ける上限。
const INPUT_LIMIT: usize = 20_480;

pub use job::{Access, Caller, Controlling, Verdict};

/// 端末のどちらの側か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// 元側 (`/dev/ptmx` を開いた側)。
    Master,
    /// 従属側。
    Slave,
}

/// 今は読み書きできないわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stall {
    /// 相手が何かすればできる。
    Wait,
    /// 相手が閉じていて、もうできない (`EIO`)。
    Broken,
}

/// 従属側を開けないわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 錠がかかっているか、元側が閉じている (`EIO`)。
    Closed,
    /// `TIOCEXCL` の後で、特権が無い (`EBUSY`)。
    Exclusive,
}

/// 開く者の特権。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opener {
    /// `CAP_SYS_ADMIN` を持つ。
    Privileged,
    /// 持たない。
    Ordinary,
}

/// 読みがどこまで待てるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    /// 待たない (`O_NONBLOCK`)。
    Nonblocking,
    /// 待てる。
    Waiting,
    /// `VTIME` の時間が過ぎた。
    Expired,
}

/// 従属側の読みが待つ時間 (`VTIME` が 0 でない非行単位の入力)。長さは 0.1 秒の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// 読み始めてから (`VMIN` が 0)。
    FromStart(u8),
    /// 最後の字が届いてから (`VMIN` が 0 でない)。始めの字は限りなく待つ。
    BetweenBytes(u8),
}

/// 消す向き (`TCFLSH` の引数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queue {
    /// 読んでいない入力。
    Input,
    /// 届けていない出力。
    Output,
    /// 両方。
    Both,
}

/// 流れの制御 (`TCXONC` の引数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// 出力を止める。
    Stop,
    /// 出力を再開する。
    Start,
    /// 相手へ `VSTOP` の字を送る。
    SendStop,
    /// 相手へ `VSTART` の字を送る。
    SendStart,
}

/// `poll` で見える様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Readiness {
    /// 読める。
    pub readable: bool,
    /// 書ける。
    pub writable: bool,
    /// 相手が閉じた (`POLLHUP`)。
    pub hung_up: bool,
    /// 誤り (`POLLERR`)。
    pub error: bool,
    /// パケットの状態が変わった (`POLLPRI`)。
    pub urgent: bool,
}

/// 元側のパケットの状態の旗 (`TIOCPKT_*`)。
const FLUSHED_INPUT: u8 = 1;
const FLUSHED_OUTPUT: u8 = 2;
const STOPPED: u8 = 4;
const STARTED: u8 = 8;
const NO_FLOW_KEYS: u8 = 16;
const FLOW_KEYS: u8 = 32;

/// 疑似端末一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pseudo {
    termios: Termios,
    discipline: Discipline,
    /// `struct winsize`。
    window: [u8; 8],
    /// 従属側を開けない (`unlockpt` の前)。
    locked: bool,
    /// 元側が開いている。
    master: bool,
    /// 開いている従属側の数。
    slaves: u32,
    /// 開いた従属側が全て閉じた。
    abandoned: bool,
    /// パケットモードなら、まだ知らせていない状態の旗。
    packet: Option<u8>,
    /// 元側が `TCOOFF` で書くのを止めた。
    master_stopped: bool,
    /// `TIOCEXCL` を受けた側。印は側ごとで、開くのを断るのは従属側の印。
    exclusive: [bool; 2],
    /// この端末を制御端末にしているセッション。
    controlling: Option<Controlling>,
}

impl Default for Pseudo {
    /// `/dev/ptmx` を開いた直後。
    fn default() -> Pseudo {
        Pseudo { termios: Termios::default(), discipline: Discipline::default(), window: [0; 8], locked: true, master: true, slaves: 0, abandoned: false, packet: None, master_stopped: false, exclusive: [false; 2], controlling: None }
    }
}
