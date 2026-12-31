//! 疑似端末の `ioctl`: 命令の番号と引数の形。端末の状態は [`Pseudo`] が持つ。
//!
//! 制御端末が要る命令は、制御端末の無いプロセスへの Linux の答えを返す。

use sake_tty_core::{End, Flow, Pseudo, Queue, Termios, TERMIOS_SIZE};

use crate::errno::Errno;

mod shape;
#[cfg(test)]
mod tests;

pub use self::shape::{Layout, When};
use self::shape::{classic, extended, read_classic, read_extended};

/// 端末への命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 設定を読む。
    Settings(Layout),
    /// 設定を替える。
    SetSettings(Layout, When),
    /// `TCSBRK`・`TCSBRKP`・`TIOCSBRK`・`TIOCCBRK` (疑似端末には送る区切りが無い)。
    Break,
    /// `TCXONC`。
    Flow,
    /// `TCFLSH`。
    Flush,
    /// `TIOCEXCL`・`TIOCNXCL`。
    Exclude(bool),
    /// `TIOCGEXCL`。
    Excluded,
    /// `TIOCGPGRP`。
    Foreground,
    /// `TIOCSPGRP`・`TIOCNOTTY`・`TIOCGSID`: 制御端末でない。
    NotControlling,
    /// `TIOCOUTQ`。
    Unsent,
    /// `TIOCSTI`: 制御端末でなく特権も無い。
    Stuff,
    /// `TIOCGSOFTCAR`。
    Carrier,
    /// `TIOCSSOFTCAR`。
    SetCarrier,
    /// `TIOCSETD`: 端末の行の扱い (`N_TTY`) の他には替えない。
    SetDiscipline,
    /// `TIOCGETD`。
    Discipline,
    /// `TIOCGWINSZ`。
    Window,
    /// `TIOCSWINSZ`。
    SetWindow,
    /// `FIONREAD`。
    Waiting,
    /// `TIOCPKT`。
    SetPacket,
    /// `TIOCGPKT`。
    Packet,
    /// `TIOCGPTN`。
    Number,
    /// `TIOCGDEV`。
    Device,
    /// `TIOCSPTLCK`。
    SetLock,
    /// `TIOCGPTLCK`。
    Lock,
    /// `TIOCSIG`: 前面のプロセスグループにシグナルを送る。
    Signal,
}

/// 命令 `command` の、端末への命令。
///
/// # 契約
/// - 後: 端末への命令でなければ `None` @test(sake-linux-core ttyctl::tests::commands_are_decoded_like_linux)
#[must_use]
pub const fn request(command: u32) -> Option<Request> {
    Some(match command {
        0x5401 => Request::Settings(Layout::Termios),
        0x5402 => Request::SetSettings(Layout::Termios, When::Now),
        0x5403 => Request::SetSettings(Layout::Termios, When::Drained),
        0x5404 => Request::SetSettings(Layout::Termios, When::Flushed),
        0x5405 => Request::Settings(Layout::Termio),
        0x5406 => Request::SetSettings(Layout::Termio, When::Now),
        0x5407 => Request::SetSettings(Layout::Termio, When::Drained),
        0x5408 => Request::SetSettings(Layout::Termio, When::Flushed),
        0x802C_542A => Request::Settings(Layout::Termios2),
        0x402C_542B => Request::SetSettings(Layout::Termios2, When::Now),
        0x402C_542C => Request::SetSettings(Layout::Termios2, When::Drained),
        0x402C_542D => Request::SetSettings(Layout::Termios2, When::Flushed),
        0x5409 | 0x5425 | 0x5427 | 0x5428 => Request::Break,
        0x540A => Request::Flow,
        0x540B => Request::Flush,
        0x540C => Request::Exclude(true),
        0x540D => Request::Exclude(false),
        0x540F => Request::Foreground,
        0x5410 | 0x5422 | 0x5429 => Request::NotControlling,
        0x5411 => Request::Unsent,
        0x5412 => Request::Stuff,
        0x5413 => Request::Window,
        0x5414 => Request::SetWindow,
        0x5419 => Request::Carrier,
        0x541A => Request::SetCarrier,
        0x541B => Request::Waiting,
        0x5420 => Request::SetPacket,
        0x5423 => Request::SetDiscipline,
        0x5424 => Request::Discipline,
        0x8004_5430 => Request::Number,
        0x8004_5432 => Request::Device,
        0x4004_5431 => Request::SetLock,
        0x8004_5438 => Request::Packet,
        0x8004_5439 => Request::Lock,
        0x8004_5440 => Request::Excluded,
        0x4004_5436 => Request::Signal,
        _ => return None,
    })
}

impl Request {
    /// 利用者の番地から読む引数の長さ。番地を読まない命令は 0。
    ///
    /// # 契約
    /// - 後: 4 か、設定の構造体の大きさ、窓の大きさ、0 @test(sake-linux-core ttyctl::tests::commands_are_decoded_like_linux)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{length: length <= 44})]
    pub const fn takes(self) -> usize {
        match self {
            Request::SetSettings(layout, _) => layout.size(),
            Request::SetWindow => 8,
            Request::SetCarrier | Request::SetDiscipline | Request::SetPacket | Request::SetLock => 4,
            Request::Settings(_) | Request::Break | Request::Flow | Request::Flush | Request::Exclude(_) | Request::Excluded | Request::Foreground | Request::NotControlling | Request::Unsent | Request::Stuff
            | Request::Carrier | Request::Discipline | Request::Window | Request::Waiting | Request::Packet | Request::Number | Request::Device | Request::Lock | Request::Signal => 0,
        }
    }

    /// `end` の側の端末 `pseudo` (番号 `number`) への命令。`argument` は引数の値、`given` は番地から読んだ内容。
    /// 利用者の番地へ書く内容を返す。
    ///
    /// # 契約
    /// - 拒む: 側に無い命令なら ENOTTY、引数の値が無いものなら EINVAL
    /// - 後: Linux の疑似端末と同じ @test(sake-linux-core ttyctl::tests::requests_answer_like_linux)
    pub fn perform(self, end: End, pseudo: &mut Pseudo, number: u32, argument: u64, given: &[u8]) -> Result<Vec<u8>, Errno> {
        let word = |value: u32| value.to_le_bytes().to_vec();
        let flag = || given.first_chunk::<4>().map(|bytes| u32::from_le_bytes(*bytes)).ok_or(Errno::BadAddress);
        let master = || match end {
            End::Master => Ok(()),
            End::Slave => Err(Errno::NotTerminal),
        };
        match self {
            Request::Settings(Layout::Termios) => return Ok(pseudo.termios().bytes().to_vec()),
            Request::Settings(Layout::Termios2) => return Ok(extended(pseudo.termios())),
            Request::Settings(Layout::Termio) => return Ok(classic(pseudo.termios())),
            Request::SetSettings(layout, when) => {
                let settings = match layout {
                    Layout::Termios => given.first_chunk::<TERMIOS_SIZE>().map(Termios::read),
                    Layout::Termios2 => read_extended(given),
                    Layout::Termio => read_classic(pseudo.termios(), given),
                };
                let settings = settings.ok_or(Errno::BadAddress)?;
                if when == When::Flushed {
                    pseudo.flush(End::Slave, Queue::Input);
                }
                pseudo.set_termios(settings);
            }
            Request::Break => {}
            Request::Flow => pseudo.flow(end, match argument {
                0 => Flow::Stop,
                1 => Flow::Start,
                2 => Flow::SendStop,
                3 => Flow::SendStart,
                _ => return Err(Errno::Invalid),
            }),
            Request::Flush => pseudo.flush(end, match argument {
                0 => Queue::Input,
                1 => Queue::Output,
                2 => Queue::Both,
                _ => return Err(Errno::Invalid),
            }),
            Request::Exclude(exclusive) => pseudo.set_exclusive(end, exclusive),
            Request::Excluded => return Ok(word(u32::from(pseudo.exclusive(end)))),
            // (制御端末でないので、従属側では読めない。元側には前面のプロセスグループが無い)
            Request::Foreground => {
                master()?;
                return Ok(word(0));
            }
            Request::NotControlling => return Err(Errno::NotTerminal),
            Request::Stuff => return Err(Errno::NotPermitted),
            Request::Carrier => return Ok(word(u32::from(pseudo.termios().carrier_ignored()))),
            Request::SetCarrier => {
                let settings = pseudo.termios().ignoring_carrier(flag()? != 0);
                pseudo.set_termios(settings);
            }
            Request::SetDiscipline => {
                if flag()? != 0 {
                    return Err(Errno::Invalid);
                }
            }
            // (出力は書いた時に届き、行の扱いは 0 (`N_TTY`) だけ)
            Request::Unsent | Request::Discipline => return Ok(word(0)),
            Request::Window => return Ok(pseudo.window().to_vec()),
            // (制御端末の無い端末の大きさの変化は、知らせる相手が無い)
            Request::SetWindow => {
                pseudo.set_window(*given.first_chunk::<8>().ok_or(Errno::BadAddress)?);
            }
            Request::Waiting => return Ok(word(u32::try_from(pseudo.queued(end)).map_err(|_| Errno::Overflow)?)),
            Request::SetPacket => {
                master()?;
                pseudo.set_packet(flag()? != 0);
            }
            Request::Packet => {
                master()?;
                return Ok(word(u32::from(pseudo.packet())));
            }
            Request::Number => {
                master()?;
                return Ok(word(number));
            }
            Request::Device => return Ok(word(device_number(number))),
            Request::SetLock => {
                master()?;
                pseudo.set_locked(flag()? != 0);
            }
            Request::Lock => {
                master()?;
                return Ok(word(u32::from(pseudo.locked())));
            }
            Request::Signal => {
                master()?;
                if !(1..=64).contains(&argument) {
                    return Err(Errno::Invalid);
                }
            }
        }
        Ok(Vec::new())
    }
}

/// 従属側 `number` の装置の番号 (`st_rdev`。大きい番号は 136)。
///
/// # 契約
/// - 後: `makedev(136, number)` @test(sake-linux-core ttyctl::tests::commands_are_decoded_like_linux)
#[must_use]
pub const fn device_number(number: u32) -> u32 {
    (136 << 8) | (number & 0xFF) | ((number & !0xFF) << 12)
}
