//! つながった一つの接続の内容を、ゲストと外の間で運ぶ。

use std::collections::VecDeque;
use std::io::{self, Read as _, Write as _};
use std::net::TcpStream;

use sake_files::{Outbound, Stalled};

use super::link::Link;

/// 後でもう一度できる失敗か。
pub(super) fn later(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted)
}

/// つながった接続。
pub(super) struct Peer<K> {
    pub(super) socket: K,
    stream: Link,
    /// ゲストから受けて、まだ外へ書いていない内容。
    upward: VecDeque<u8>,
    /// 外から受けて、まだゲストへ送っていない内容。
    downward: VecDeque<u8>,
    /// ゲストが送りを終えた。
    guest_done: bool,
    /// それを外へ伝えた。
    pub(super) shut: bool,
    /// 外の相手が送りを終えた。
    network_done: bool,
    /// それをゲストへ伝えた。
    finished: bool,
}

/// 一回運んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    /// 何も運べなかった。
    Still,
    /// 何か運んだ。
    Moved,
    /// 両方の向きが終わった。
    Closed,
    /// 外の相手が切断した。
    NetworkReset,
    /// ゲストが読み残して閉じたか、閉じた後に内容が届いた。
    GuestGone,
}

impl<K> Peer<K> {
    pub(super) const fn new(socket: K, stream: Link) -> Peer<K> {
        Peer { socket, stream, upward: VecDeque::new(), downward: VecDeque::new(), guest_done: false, shut: false, network_done: false, finished: false }
    }

    /// 接続の下の TCP のソケット。
    pub(super) const fn socket_of(&self) -> &TcpStream {
        self.stream.socket()
    }

    /// ゲストから外へ運ぶ。
    fn upload<O: Outbound<Socket = K>>(&mut self, wire: &mut O, piece: &mut [u8]) -> Result<Turn, Stalled> {
        let mut turn = Turn::Still;
        if self.upward.is_empty() && !self.guest_done {
            match wire.receive(&self.socket, piece) {
                Ok(count) => {
                    self.guest_done = count == 0;
                    self.upward.extend(piece.iter().take(count));
                    turn = Turn::Moved;
                }
                Err(Stalled::Later) => {}
                Err(Stalled::Gone) => return Ok(Turn::GuestGone),
                Err(broken @ Stalled::Broken(_)) => return Err(broken),
            }
        }
        if !self.upward.is_empty() {
            match self.stream.write(self.upward.make_contiguous()) {
                Ok(count) => {
                    self.upward.drain(..count);
                    if count > 0 {
                        turn = Turn::Moved;
                    }
                }
                Err(error) if later(&error) => {}
                Err(_) => return Ok(Turn::NetworkReset),
            }
        }
        match self.stream.flush() {
            Ok(()) => {}
            Err(error) if later(&error) => return Ok(turn),
            Err(_) => return Ok(Turn::NetworkReset),
        }
        if self.upward.is_empty() && self.guest_done && !self.shut {
            // (相手が先に切っていれば、伝える先が無い)
            match self.stream.close_writing() {
                Ok(()) => {
                    self.shut = true;
                    turn = Turn::Moved;
                }
                Err(error) if later(&error) => {}
                Err(_) => return Ok(Turn::NetworkReset),
            }
        }
        Ok(turn)
    }

    /// 外からゲストへ運ぶ。
    fn download<O: Outbound<Socket = K>>(&mut self, wire: &mut O, piece: &mut [u8]) -> Result<Turn, Stalled> {
        let mut turn = Turn::Still;
        if self.downward.is_empty() && !self.network_done {
            match self.stream.read(piece) {
                Ok(count) => {
                    self.network_done = count == 0;
                    self.downward.extend(piece.iter().take(count));
                    turn = Turn::Moved;
                }
                Err(error) if later(&error) => {}
                Err(_) => return Ok(Turn::NetworkReset),
            }
        }
        if !self.downward.is_empty() {
            match wire.send(&self.socket, self.downward.make_contiguous()) {
                Ok(count) => {
                    self.downward.drain(..count);
                    turn = Turn::Moved;
                }
                Err(Stalled::Later) => {}
                Err(Stalled::Gone) => return Ok(Turn::GuestGone),
                Err(broken @ Stalled::Broken(_)) => return Err(broken),
            }
        } else if self.network_done && !self.finished {
            wire.finish(&self.socket)?;
            self.finished = true;
            turn = Turn::Moved;
        }
        Ok(turn)
    }

    pub(super) fn carry<O: Outbound<Socket = K>>(&mut self, wire: &mut O, piece: &mut [u8]) -> Result<Turn, Stalled> {
        let up = self.upload(wire, piece)?;
        if matches!(up, Turn::NetworkReset | Turn::GuestGone) {
            return Ok(up);
        }
        let down = self.download(wire, piece)?;
        if matches!(down, Turn::NetworkReset | Turn::GuestGone) {
            return Ok(down);
        }
        if self.shut && self.finished {
            return Ok(Turn::Closed);
        }
        Ok(if down == Turn::Still { up } else { down })
    }
}
