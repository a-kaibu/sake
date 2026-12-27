//! sake の中で待ち受ける口。ゲストの接続を受け付け、口の相手 ([`Protocol`]) との間でバイトを運ぶ。

use sake_files::store::Store;
use sake_files::{Failure, HostListener, HostSocket, Refusal, SocketName};
use sake_linux::disk::Disk;

use super::Ended;

/// 一度に受け取る長さ。
const PIECE: usize = 65_536;

/// 接続ごとのバイト列を受けてバイト列を返す相手。
pub(super) trait Protocol {
    /// 一つの接続。
    type Client: Copy;

    /// 新しい接続。受けられる数を超えれば無い。
    fn connect(&mut self) -> Option<Self::Client>;
    /// 届いたバイトを受ける。接続を切るなら偽。
    fn receive(&mut self, client: Self::Client, bytes: &[u8]) -> Result<bool, Box<Ended>>;
    /// 接続に送るバイトを取り出す。
    fn take(&mut self, client: Self::Client) -> Vec<u8>;
    /// 接続を閉じる。
    fn disconnect(&mut self, client: Self::Client) -> Result<(), Box<Ended>>;
}

/// 待ち受ける口と、そこへの接続。
pub(super) struct Port<P: Protocol> {
    pub(super) protocol: P,
    listeners: Vec<HostListener>,
    peers: Vec<(HostSocket, P::Client)>,
}

const fn socket(failure: Failure) -> Ended {
    Ended::Socket(failure)
}

impl<P: Protocol> Port<P> {
    /// `directory` を作り、`names` で待ち受ける。
    pub(super) fn listen<S: Store>(disk: &mut Disk<S>, protocol: P, directory: &[u8], names: &[SocketName<'_>]) -> Result<Port<P>, Failure> {
        disk.host_directory(directory)?;
        let listeners = names.iter().map(|name| disk.host_listen(*name)).collect::<Result<_, _>>()?;
        Ok(Port { protocol, listeners, peers: Vec::new() })
    }

    /// 待っている接続を受け付け、届いたバイトを相手に渡して、返すバイトを送る。何かが動けば真。
    pub(super) fn pump<S: Store>(&mut self, disk: &mut Disk<S>) -> Result<bool, Box<Ended>> {
        let mut moved = false;
        for listener in &self.listeners {
            while let Some(accepted) = disk.host_accept(listener).map_err(socket)? {
                // 接続の数が上限なら、本物と同じに閉じる。
                match self.protocol.connect() {
                    Some(client) => self.peers.push((accepted, client)),
                    None => disk.host_close(accepted).map_err(socket)?,
                }
                moved = true;
            }
        }
        let mut closed = Vec::new();
        let mut piece = vec![0; PIECE];
        for (at, (peer, client)) in self.peers.iter().enumerate() {
            loop {
                let count = match disk.host_receive(peer, &mut piece) {
                    Ok(count) => count,
                    Err(Failure::Refused(Refusal::WouldBlock)) => break,
                    Err(Failure::Refused(Refusal::ConnectionReset)) => 0,
                    Err(failure) => return Err(socket(failure).into()),
                };
                if count == 0 {
                    closed.push(at);
                    break;
                }
                moved = true;
                if !self.protocol.receive(*client, piece.get(..count).unwrap_or_default())? {
                    closed.push(at);
                    break;
                }
            }
        }
        moved |= self.flush(disk, &mut closed)?;
        closed.sort_unstable();
        closed.dedup();
        for at in closed.into_iter().rev() {
            let (peer, client) = self.peers.remove(at);
            self.protocol.disconnect(client)?;
            disk.host_close(peer).map_err(socket)?;
            moved = true;
        }
        Ok(moved)
    }

    /// 溜まったバイトを送る。受け取らなくなった接続は `closed` に入れる。
    fn flush<S: Store>(&mut self, disk: &mut Disk<S>, closed: &mut Vec<usize>) -> Result<bool, Box<Ended>> {
        let mut moved = false;
        for (at, (peer, client)) in self.peers.iter().enumerate() {
            let outgoing = self.protocol.take(*client);
            if outgoing.is_empty() {
                continue;
            }
            match disk.host_send(peer, &outgoing) {
                Ok(()) => moved = true,
                Err(Failure::Refused(Refusal::NoReader)) => closed.push(at),
                Err(failure) => return Err(socket(failure).into()),
            }
        }
        Ok(moved)
    }
}
