//! TCP と伝文の送り受け。

use super::*;
use sake_mem::guest::len64;
use crate::end::state;
use sake_files::{Endpoint, Reception, Refusal, SocketKind, SocketName};
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, Message, Name};
use crate::calls::files::{done, failure};
use super::{MOST_SENT, Got, total, datagram_message, local_address, internet_message, room};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `AF_INET` の `connect`。
    pub(super) fn internet_connect(&mut self, fd: i32, address: &[u8]) -> Result<u64, Failure> {
        let (address, port) = socket::internet_peer(address)?;
        match self.disk.files.internet_connect(fd, Endpoint { address, port }) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(fd, 0)?),
            other => done(other),
        }
    }

    /// `AF_INET` の流れへ `pieces` の内容を送る。相手の列に入り切らなければ、残りを待つ。
    ///
    /// # 契約
    /// - 拒む: 送れなければ EPIPE (旗が無ければ SIGPIPE)、切断を知らせる一度は ECONNRESET、一杯で待たなければ EAGAIN、
    ///   読めなければ EFAULT
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、途中まで送って待つ
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_internet(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
        let gathered = self.gather(pieces)?;
        let sent = usize::try_from(self.done()).map_err(|_| state("送った長さ"))?;
        let rest = gathered.data.get(sent..).ok_or_else(|| state("送った長さ"))?;
        let now = match self.disk.files.internet_send(fd, rest) {
            Ok(now) => now,
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => 0,
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if message.quiet => return Err(Errno::NoReader.into()),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => return Err(self.unread()),
            Err(other) => return Err(failure(other)),
        };
        let total = len64(sent.saturating_add(now));
        if now < rest.len() {
            // (待たない印か旗があれば、入った分を答える。無ければ、空くまで待って残りを送る)
            let refused = if message.nonblocking { Errno::Again.into() } else { self.blocked(fd, total)? };
            return match refused {
                Failure::Errno(_) if total > 0 => Ok(total),
                other @ (Failure::Errno(_) | Failure::Waits(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_)) => Err(other),
            };
        }
        if !gathered.whole && total == 0 {
            return Err(Errno::BadAddress.into());
        }
        Ok(total)
    }

    /// `AF_INET` の流れから受ける。
    pub(super) fn receive_internet(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
        let mut data = room(total(pieces))?;
        let count = match self.disk.files.internet_receive(fd, &mut data, message.peek) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked_receiving(fd, 0)?),
            other => other.map_err(failure)?,
        };
        self.scatter(data.get(..count).ok_or_else(|| state("受けた長さ"))?, pieces)?;
        Ok(len64(count))
    }

    /// sendto(2): `to` は番地とその長さ。`send` は番地の無い `sendto`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、扱わない旗や繋がっていない伝文は扱わない使い方、
    ///   番地があれば、つながっていれば EISCONN で他は EOPNOTSUPP、つながっていなければ ENOTCONN、送る向きが閉じていれば
    ///   EPIPE (旗が無ければ SIGPIPE)、読めなければ EFAULT
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Piece, u32, Piece) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_to(&mut self, fd: i32, (start, length): Piece, flags: u32, (to, to_length): Piece) -> Result<u64, Failure> {
        if self.internet_stream(fd) {
            // (つながった TCP は、添えた番地を見ない)
            let message = internet_message(flags)?;
            return self.send_internet(fd, &[(start, length)], message);
        }
        if self.disk.files.socket_kind(fd).map_err(failure)? == SocketKind::Datagram {
            let message = datagram_message(flags)?;
            let address = if to != 0 && to_length != 0 { Some(self.address(to, u32::try_from(to_length).map_err(|_| Errno::Invalid)?)?) } else { None };
            return self.send_datagram(fd, &[(start, length)], address.as_deref(), message.nonblocking);
        }
        let message = self.stream_message(fd, flags)?;
        self.send_stream(fd, &[(start, length)], to != 0 && to_length != 0, message)
    }

    /// 流れのソケットで `pieces` の内容を送る。`addressed` は番地を添えたか。
    ///
    /// # 契約
    /// - 拒む: 番地を添えれば、つながっていれば EISCONN で他は EOPNOTSUPP、つながっていなければ ENOTCONN、送る向きが
    ///   閉じていれば EPIPE (旗が無ければ SIGPIPE)、読めなければ EFAULT
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], bool, Message) -> Result<u64, Failure>)]
    pub(super) fn send_stream(&mut self, fd: i32, pieces: &[Piece], addressed: bool, message: Message) -> Result<u64, Failure> {
        let connected = self.disk.files.socket_piece(fd);
        if addressed {
            return Err(if connected.is_some() { Errno::AlreadyConnected.into() } else { Errno::NotSupported.into() });
        }
        let Some(piece) = connected else { return Err(Errno::NotConnected.into()) };
        let gathered = self.gather(pieces)?;
        self.send_pieces(fd, gathered, piece, message.quiet)
    }

    /// `pieces` の内容を一つの伝文にして送る。`to` は番地。
    ///
    /// # 契約
    /// - 拒む: 番地が合わなければ EINVAL、読めなければ EFAULT、他は伝文の送りの理由
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 残っていた失敗を忘れるか、スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Option<&[u8]>, bool) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_datagram(&mut self, fd: i32, pieces: &[Piece], to: Option<&[u8]>, dontwait: bool) -> Result<u64, Failure> {
        if self.disk.files.routing(fd) {
            return self.route_send(fd, pieces, to);
        }
        if self.disk.files.internet_endpoint(fd).is_some() {
            return self.send_udp(fd, pieces, to);
        }
        let to = match to {
            None => None,
            Some(address) => Some(match socket::name(address)? {
                Name::Abstract(name) => SocketName::Abstract(name),
                Name::Path(name) => SocketName::File(name),
            }),
        };
        let asked = total(pieces);
        // (長すぎることは、内容を読むより先に分かる)
        if asked > MOST_SENT {
            return Err(Errno::MessageTooLong.into());
        }
        let gathered = self.gather(pieces)?;
        if !gathered.whole {
            return Err(Errno::BadAddress.into());
        }
        match self.disk.files.send_message(fd, to, &gathered.data) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if dontwait => Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(fd, 0)?),
            other => other.map(|()| asked).map_err(failure),
        }
    }

    /// 伝文を一つ受けて `pieces` に写す。
    ///
    /// # 契約
    /// - 拒む: 何も無くて待たないなら EAGAIN、写せなければ EFAULT (覗くのでなければ伝文は無くなる)
    /// - 後: 写した長さ (`MSG_TRUNC` なら伝文の長さ) と送り手の名前 @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<Got, Failure>)]
    pub(in crate::calls) fn receive_datagram(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<Got, Failure> {
        let asked = total(pieces);
        let mut data = room(asked)?;
        if self.disk.files.routing(fd) {
            return self.route_receive(fd, &mut data, pieces, message);
        }
        if self.disk.files.internet_endpoint(fd).is_some() {
            return self.receive_udp(fd, &mut data, pieces, message);
        }
        let got = match self.disk.files.receive(fd, &mut data, Reception { keep: message.peek, dontwait: message.nonblocking }) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        self.scatter(data.get(..got.copied).ok_or_else(|| state("受けた長さ"))?, pieces)?;
        let length = len64(if message.whole { got.full } else { got.copied });
        let from = if got.from.is_empty() { Vec::new() } else { local_address(&got.from)? };
        Ok(Got { length, from, truncated: got.full > got.copied })
    }

    /// UDP の伝文を一つ送る。
    pub(super) fn send_udp(&mut self, fd: i32, pieces: &[Piece], to: Option<&[u8]>) -> Result<u64, Failure> {
        let to = match to {
            None => None,
            Some(address) => {
                let (address, port) = socket::internet_destination(address)?;
                Some(Endpoint { address, port })
            }
        };
        let gathered = self.gather(pieces)?;
        if !gathered.whole {
            return Err(Errno::BadAddress.into());
        }
        done(self.disk.files.datagram_send(fd, to, &gathered.data))?;
        Ok(len64(gathered.data.len()))
    }

    /// UDP の伝文を一つ受ける。
    pub(super) fn receive_udp(&mut self, fd: i32, data: &mut [u8], pieces: &[Piece], message: Message) -> Result<Got, Failure> {
        let got = match self.disk.files.datagram_receive(fd, data, Reception { keep: message.peek, dontwait: message.nonblocking }) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        self.scatter(data.get(..got.copied).ok_or_else(|| state("受けた長さ"))?, pieces)?;
        let length = len64(if message.whole { got.length } else { got.copied });
        let from = got.from.map(|Endpoint { address, port }| socket::internet_address((address, port)).to_vec()).absent(Absent::Empty, Vec::new());
        Ok(Got { length, from, truncated: got.length > got.copied })
    }
}
