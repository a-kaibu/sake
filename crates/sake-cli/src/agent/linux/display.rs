//! 実行の終わり方と、X サーバーとゲストの接続 ([`super`])。

use std::process::ExitCode;

use sake_files::store::Store;
use sake_files::{Failure, HostListener, HostSocket, Refusal, SocketName};
use sake_geom::Size;
use sake_linux::disk::Disk;
use sake_linux::end::End;
use sake_x11::{Client, Server, Unsupported};

/// X の画面の大きさ。
const SIZE: Size<u16> = Size { width: 1024, height: 768 };
/// X サーバーの待ち受ける名前。
const SOCKET: &[u8] = b"/tmp/.X11-unix/X0";
/// 一度に受け取る長さ。
const PIECE: usize = 65_536;

/// 実行が終わった理由。
#[derive(Debug)]
pub(crate) enum Ended {
    /// プロセスが全て終わったか、sake の扱わないものに当たった。
    Guest(End),
    /// X サーバーが扱わない要求。
    Display(Unsupported),
    /// ホストの相手の口が失敗した。
    Socket(Failure),
}

impl Ended {
    /// このプロセスの終了コード。
    pub(crate) fn code(&self) -> ExitCode {
        ExitCode::from(self.byte())
    }

    /// shell と同じ終了コードの値。
    pub(super) const fn byte(&self) -> u8 {
        match self {
            Ended::Guest(End::Exited(code)) => *code,
            Ended::Guest(End::Signaled(signal)) => signal.number().saturating_add(128),
            Ended::Guest(End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) | Ended::Display(_) | Ended::Socket(_) => crate::NOT_EXITED,
        }
    }
}

/// X サーバーと、ゲストの接続。
pub(super) struct Display {
    pub(super) server: Server,
    listeners: Vec<HostListener>,
    peers: Vec<(HostSocket, Client)>,
}

impl Display {
    /// `disk` に待ち受けの口を作る。
    pub(super) fn listen<S: Store>(disk: &mut Disk<S>) -> Result<Display, Failure> {
        disk.host_directory(b"/tmp/.X11-unix")?;
        let listeners = vec![disk.host_listen(SocketName::Abstract(SOCKET))?, disk.host_listen(SocketName::File(SOCKET))?];
        Ok(Display { server: Server::new(SIZE), listeners, peers: Vec::new() })
    }

    /// 待っている接続を受け付け、届いた要求を実行して、返事と出来事を送る。何かが動けば真。
    pub(super) fn pump<S: Store>(&mut self, disk: &mut Disk<S>) -> Result<bool, Box<Ended>> {
        let mut moved = false;
        for listener in &self.listeners {
            while let Some(socket) = disk.host_accept(listener).map_err(Ended::Socket)? {
                // 接続の数が上限なら、本物と同じに閉じる。
                match self.server.connect() {
                    Some(client) => self.peers.push((socket, client)),
                    None => disk.host_close(socket).map_err(Ended::Socket)?,
                }
                moved = true;
            }
        }
        let mut closed = Vec::new();
        let mut piece = vec![0; PIECE];
        for (at, (socket, client)) in self.peers.iter().enumerate() {
            loop {
                let count = match disk.host_receive(socket, &mut piece) {
                    Ok(count) => count,
                    Err(Failure::Refused(Refusal::WouldBlock)) => break,
                    Err(Failure::Refused(Refusal::ConnectionReset)) => 0,
                    Err(failure) => return Err(Box::new(Ended::Socket(failure))),
                };
                if count == 0 {
                    closed.push(at);
                    break;
                }
                moved = true;
                match self.server.receive(*client, piece.get(..count).unwrap_or_default()) {
                    Ok(Ok(())) => {}
                    Ok(Err(what)) => return Err(Box::new(Ended::Display(what))),
                    Err(sake_x11::Gone) => {
                        closed.push(at);
                        break;
                    }
                }
            }
        }
        moved |= self.flush(disk, &mut closed)?;
        closed.sort_unstable();
        closed.dedup();
        for at in closed.into_iter().rev() {
            let (socket, client) = self.peers.remove(at);
            self.server.disconnect(client).map_err(Ended::Display)?;
            disk.host_close(socket).map_err(Ended::Socket)?;
            moved = true;
        }
        Ok(moved)
    }

    /// 溜まった返事と出来事を送る。受け取らなくなった接続は `closed` に入れる。
    fn flush<S: Store>(&mut self, disk: &mut Disk<S>, closed: &mut Vec<usize>) -> Result<bool, Box<Ended>> {
        let mut moved = false;
        for (at, (socket, client)) in self.peers.iter().enumerate() {
            let outgoing = self.server.take(*client);
            if outgoing.is_empty() {
                continue;
            }
            match disk.host_send(socket, &outgoing) {
                Ok(()) => moved = true,
                Err(Failure::Refused(Refusal::NoReader)) => closed.push(at),
                Err(failure) => return Err(Box::new(Ended::Socket(failure))),
            }
        }
        Ok(moved)
    }
}
