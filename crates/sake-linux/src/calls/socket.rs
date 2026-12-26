//! ソケットの呼び出し。判断は `sake_linux_core::socket`、状態は `sake_files` が持つ。

use sake_mem::guest::len64;
use sake_num::Absent;
use crate::end::state;
use sake_files::{Reception, Refusal, Shut, SocketKind, SocketName, Status};
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, Asked, Kind, Message, Name, Peer};

use super::files::{done, failure, shown};
use super::*;

/// 一度に送り受けする長さの上限 (これより長い送りは、持てる量を超える)。
const MOST_SENT: u64 = 1 << 20;

/// 受けた伝文の答え。
pub(super) struct Got {
    /// 呼び出しの答えにする長さ。
    pub(super) length: u64,
    /// 送り手の名前。無ければ空。
    pub(super) from: Vec<u8>,
}

/// 伝文のソケットの送り受けの旗。帯の外 (`MSG_OOB`) は EOPNOTSUPP、他の知らない旗は扱わない使い方。
fn datagram_message(flags: u32) -> Result<Message, Failure> {
    if flags & OUT_OF_BAND != 0 {
        return Err(Errno::NotSupported.into());
    }
    socket::message(flags).ok_or(Failure::Unsupported(Case::SocketOperation))
}

/// 送り受けする内容を置く所。
fn room(length: u64) -> Result<Vec<u8>, Failure> {
    let size = usize::try_from(length.min(MOST_SENT)).map_err(|_| state("送り受けする長さ"))?;
    Ok(vec![0; size])
}
/// MSG_OOB。
const OUT_OF_BAND: u32 = 1;
/// `connect` の番地の長さの上限 (`sockaddr_storage`。超えると EINVAL)。
const STORAGE: usize = 128;
/// `socketcall` の番号の上限 (`SYS_SENDMMSG`)。
const LAST_OPERATION: u32 = 20;
/// `socketcall` の `socket`。
const MAKE: u32 = 1;
/// `socketcall` の `bind`。
const BIND: u32 = 2;
/// `socketcall` の `listen`。
const LISTEN: u32 = 4;
/// `socketcall` の `accept`。
const ACCEPT: u32 = 5;
/// `socketcall` の `send`。
const SEND: u32 = 9;
/// `socketcall` の `recv`。
const RECEIVE: u32 = 10;
/// `socketcall` の `sendto`。
const SEND_TO: u32 = 11;
/// `socketcall` の `recvfrom`。
const RECEIVE_FROM: u32 = 12;
/// `socketcall` の `shutdown`。
const SHUTDOWN: u32 = 13;
/// `socketcall` の `accept4`。
const ACCEPT_WITH: u32 = 18;
/// `socketcall` の `getsockname`。
const NAME: u32 = 6;
/// `socketcall` の `getpeername`。
const PEER_NAME: u32 = 7;
/// `socketcall` の `connect`。
const CONNECT: u32 = 3;
/// `socketcall` の `socketpair`。
const PAIR: u32 = 8;

/// どちらの名前を聞くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// 自分 (getsockname)。
    Own,
    /// 相手 (getpeername)。
    Peer,
}

/// ファイルの層の持つソケットの種類の、呼び出しの判断の側の値。
pub(crate) const fn socket_kind(kind: SocketKind) -> Kind {
    match kind {
        SocketKind::Stream => Kind::Stream,
        SocketKind::Datagram => Kind::Datagram,
        SocketKind::Packet => Kind::Packet,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// socket(2)。
    ///
    /// # 契約
    /// - 拒む: 引数が合わなければその理由、AF_UNIX の他の家族は扱わない使い方、記述子が空いていなければ EMFILE
    /// - 後: 繋がっていないソケットの記述子 @test(processes_behave_like_linux)
    /// - 変える: self.disk
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn socket(&mut self, domain: u32, kind: u32, protocol: u32) -> Result<u64, Failure> {
        let Some(made) = socket::made(Asked { domain, kind, protocol })? else { return Err(Failure::Unsupported(Case::SocketFamily)) };
        let family = match made.kind {
            Kind::Stream => SocketKind::Stream,
            Kind::Datagram => SocketKind::Datagram,
            Kind::Packet => SocketKind::Packet,
        };
        let status = if made.nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
        self.disk.files.socket(family, status, made.close_on_exec).map(shown).map_err(failure)
    }

    /// socketpair(2): 二つの記述子の番号は `at` に書く。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、記述子が二つ空いていなければ EMFILE、番号を書けなければ EFAULT、引数が合わなければ
    ///   その理由、AF_UNIX の流れと伝文の他は扱わない使い方
    /// - 後: つながった二つのソケット @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.memory — 番号を書いた後で断る (Linux と同じ)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Asked, Address) -> Result<u64, Failure>)]
    pub(super) fn socket_pair(&mut self, asked: Asked, at: Address) -> Result<u64, Failure> {
        let made = socket::made(asked);
        if !socket::known_flags(asked.kind) {
            return Err(Errno::Invalid.into());
        }
        let (first, second) = self.disk.files.free_pair().map_err(failure)?;
        let mut numbers = [0; 8];
        for (to, from) in numbers.iter_mut().zip(first.to_le_bytes().into_iter().chain(second.to_le_bytes())) {
            *to = from;
        }
        if self.memory.copy_out(at, &numbers)? < numbers.len() {
            return Err(Errno::BadAddress.into());
        }
        let Some(made) = made? else { return Err(Failure::Unsupported(Case::SocketFamily)) };
        let family = match made.kind {
            Kind::Stream => SocketKind::Stream,
            Kind::Datagram => SocketKind::Datagram,
            Kind::Packet => return Err(Failure::Unsupported(Case::SocketOperation)),
        };
        let status = if made.nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
        self.disk.files.socket_pair(family, status, made.close_on_exec).map_err(failure)?;
        Ok(0)
    }

    /// `at` の、長さ `length` の番地を読む。
    ///
    /// # 契約
    /// - 拒む: 長すぎれば EINVAL、読めなければ EFAULT
    /// - 後: 番地のバイト列 @test(processes_behave_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, u32) -> Result<Vec<u8>, Failure>)]
    fn address(&mut self, at: Address, length: u32) -> Result<Vec<u8>, Failure> {
        let Some(length) = usize::try_from(length).ok().filter(|length| *length <= STORAGE) else { return Err(Errno::Invalid.into()) };
        let mut address = vec![0; length];
        if self.memory.copy_in(at, &mut address)? < length {
            return Err(Errno::BadAddress.into());
        }
        Ok(address)
    }

    /// connect(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、番地が長すぎれば EINVAL、読めなければ EFAULT、ソケットでなければ ENOTSOCK、
    ///   番地が合わなければ EINVAL、名前が無ければ ENOENT、待っている相手が居なければ ECONNREFUSED
    /// - 後: 伝文のソケットが相手を外せば 0 @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばすか、たどったリンクの読んだ時刻を残した後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn connect(&mut self, fd: i32, at: Address, length: u32) -> Result<u64, Failure> {
        self.disk.files.opened(fd).map_err(failure)?;
        let address = self.address(at, length)?;
        let kind = socket_kind(self.disk.files.socket_kind(fd).map_err(failure)?);
        match socket::peer(kind, &address)? {
            Peer::Nobody => done(self.disk.files.disconnect(fd)),
            Peer::Named(Name::Abstract(name)) => self.joined(fd, SocketName::Abstract(name)),
            Peer::Named(Name::Path(name)) => self.joined(fd, SocketName::File(name)),
        }
    }

    /// 名前の相手につなぐ。列が一杯なら、待つ印があれば受け付けを待つ。
    fn joined(&mut self, fd: i32, name: SocketName<'_>) -> Result<u64, Failure> {
        match self.disk.files.connect(fd, name) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(fd, 0)?),
            other => done(other),
        }
    }

    /// sendto(2): `to` は番地とその長さ。`send` は番地の無い `sendto`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、扱わない旗や繋がっていない伝文は扱わない使い方、
    ///   番地があれば、つながっていれば EISCONN で他は EOPNOTSUPP、つながっていなければ ENOTCONN、送る向きが閉じていれば
    ///   EPIPE (旗が無ければ SIGPIPE)、読めなければ EFAULT
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, u32, Piece) -> Result<u64, Failure>)]
    pub(super) fn send_to(&mut self, fd: i32, (start, length): Piece, flags: u32, (to, to_length): Piece) -> Result<u64, Failure> {
        if self.disk.files.socket_kind(fd).map_err(failure)? == SocketKind::Datagram {
            let message = datagram_message(flags)?;
            let address = if to != 0 && to_length != 0 { Some(self.address(to, u32::try_from(to_length).map_err(|_| Errno::Invalid)?)?) } else { None };
            return self.send_datagram(fd, &[(start, length)], address.as_deref(), message.nonblocking);
        }
        let message = self.stream_message(fd, flags)?;
        let connected = self.disk.files.socket_piece(fd);
        if to != 0 && to_length != 0 {
            return Err(if connected.is_some() { Errno::AlreadyConnected.into() } else { Errno::NotSupported.into() });
        }
        let Some(piece) = connected else { return Err(Errno::NotConnected.into()) };
        let mut data = room(length)?;
        let copied = self.memory.copy_in(start, &mut data)?;
        // (相手が受けないことは、内容を読むより先に分かる。読めない番地に当たった塊は送らない)
        self.delivered(fd, &[], message.quiet)?;
        if copied < data.len() {
            data.truncate(copied.checked_div(piece).absent(Absent::Empty, 0).saturating_mul(piece));
            if data.is_empty() {
                return Err(Errno::BadAddress.into());
            }
        }
        self.delivered(fd, &data, message.quiet)?;
        Ok(len64(data.len()))
    }

    /// `pieces` の内容を一つの伝文にして送る。`to` は番地。
    ///
    /// # 契約
    /// - 拒む: 番地が合わなければ EINVAL、読めなければ EFAULT、他は伝文の送りの理由
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 残っていた失敗を忘れるか、スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Option<&[u8]>, bool) -> Result<u64, Failure>)]
    pub(super) fn send_datagram(&mut self, fd: i32, pieces: &[Piece], to: Option<&[u8]>, dontwait: bool) -> Result<u64, Failure> {
        let to = match to {
            None => None,
            Some(address) => Some(match socket::name(address)? {
                Name::Abstract(name) => SocketName::Abstract(name),
                Name::Path(name) => SocketName::File(name),
            }),
        };
        let asked = pieces.iter().fold(0u64, |sum, (_, length)| sum.saturating_add(*length));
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<Got, Failure>)]
    pub(super) fn receive_datagram(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<Got, Failure> {
        let asked = pieces.iter().fold(0u64, |sum, (_, length)| sum.saturating_add(*length));
        let mut data = room(asked)?;
        let got = match self.disk.files.receive(fd, &mut data, Reception { keep: message.peek, dontwait: message.nonblocking }) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        let mut rest = data.get(..got.copied).ok_or_else(|| state("受けた長さ"))?;
        for &(start, length) in pieces {
            let count = usize::try_from(length.min(len64(rest.len()))).map_err(|_| state("写す長さ"))?;
            let (piece, after) = rest.split_at_checked(count).ok_or_else(|| state("写す長さ"))?;
            if self.memory.copy_out(start, piece)? < piece.len() {
                return Err(Errno::BadAddress.into());
            }
            rest = after;
        }
        let length = len64(if message.whole { got.full } else { got.copied });
        Ok(Got { length, from: got.from })
    }

    /// 流れのソケットの送り受けの旗を読む。伝文のソケットと扱わない旗は扱わない使い方。
    fn stream_message(&self, fd: i32, flags: u32) -> Result<Message, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        match (kind, socket::message(flags)) {
            (SocketKind::Stream, Some(message)) if !message.whole => Ok(message),
            (SocketKind::Stream | SocketKind::Datagram | SocketKind::Packet, _) => Err(Failure::Unsupported(Case::SocketOperation)),
        }
    }

    /// 組の相手へ送る。受けない相手なら EPIPE で、`quiet` でなければ SIGPIPE も送る。
    fn delivered(&mut self, fd: i32, data: &[u8], quiet: bool) -> Result<(), Failure> {
        match self.disk.files.write(fd, data) {
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if quiet => Err(Errno::NoReader.into()),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => Err(self.unread()),
            other => other.map_err(failure),
        }
    }

    /// recvfrom(2): 送り手の名前は、`from` があれば `size` の長さの所に書く。`recv` は番地の無い `recvfrom`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、扱わない旗や繋がっていない伝文は扱わない使い方、
    ///   つながっていなければ EINVAL、何も無くて待たないなら EAGAIN、写せなければ EFAULT
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, u32, Piece) -> Result<u64, Failure>)]
    pub(super) fn receive_from(&mut self, fd: i32, (start, length): Piece, flags: u32, (from, size): Piece) -> Result<u64, Failure> {
        if self.disk.files.socket_kind(fd).map_err(failure)? == SocketKind::Datagram {
            let message = datagram_message(flags)?;
            let got = self.receive_datagram(fd, &[(start, length)], message)?;
            if from != 0 {
                if got.from.is_empty() {
                    self.write_length(size, 0)?;
                } else {
                    self.write_address(&got.from, from, size)?;
                }
            }
            return Ok(got.length);
        }
        let message = self.stream_message(fd, flags)?;
        if self.disk.files.socket_piece(fd).is_none() {
            return Err(Errno::Invalid.into());
        }
        let got = if length == 0 {
            // (何も受けない呼び出しも、内容が無ければ待つ)
            match self.disk.files.look(fd, &mut [0]) {
                Ok(_) => 0,
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
                Err(other) => return Err(failure(other)),
            }
        } else if message.peek {
            let mut data = room(length)?;
            let count = match self.disk.files.peek(fd, &mut data) {
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
                other => other.map_err(failure)?,
            };
            let found = data.get(..count).ok_or_else(|| state("見た長さ"))?;
            if self.memory.copy_out(start, found)? < found.len() {
                return Err(Errno::BadAddress.into());
            }
            len64(count)
        } else {
            self.read_pipe(fd, &[(start, length)], message.nonblocking)?
        };
        if from != 0 {
            let name = self.disk.files.peer_name(fd).map_err(failure)?;
            // (送り手に名前が無いか、何も受けなければ、長さは 0)
            if name.is_empty() || got == 0 {
                self.write_length(size, 0)?;
            } else {
                self.write_address(&name, from, size)?;
            }
        }
        Ok(got)
    }

    /// 番地の長さの欄を読んで確かめ、`length` を書く。
    fn write_length(&mut self, size: Address, length: u32) -> Result<(), Failure> {
        let mut room = [0; 4];
        if self.memory.copy_in(size, &mut room)? < room.len() {
            return Err(Errno::BadAddress.into());
        }
        if i32::from_le_bytes(room) < 0 {
            return Err(Errno::Invalid.into());
        }
        if self.memory.copy_out(size, &length.to_le_bytes())? < 4 { Err(Errno::BadAddress.into()) } else { Ok(()) }
    }

    /// shutdown(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、向きが 2 を超えれば EINVAL、待ち受けていれば扱わない使い方
    /// - 後: 0 @test(processes_behave_like_linux)
    /// - 変える: self.disk
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<u64, Failure>)]
    pub(super) fn shutdown(&mut self, fd: i32, how: u32) -> Result<u64, Failure> {
        self.disk.files.socket_kind(fd).map_err(failure)?;
        let shut = match how {
            0 => Shut { read: true, write: false },
            1 => Shut { read: false, write: true },
            2 => Shut { read: true, write: true },
            _ => return Err(Errno::Invalid.into()),
        };
        done(self.disk.files.shutdown(fd, shut))
    }

    /// listen(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、伝文のソケットなら EOPNOTSUPP、名前が無いか
    ///   つながっていれば EINVAL
    /// - 後: 0 @test(processes_behave_like_linux)
    /// - 変える: self.disk
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<u64, Failure>)]
    pub(super) fn listen(&mut self, fd: i32, backlog: u32) -> Result<u64, Failure> {
        done(self.disk.files.listen(fd, backlog))
    }

    /// accept4(2): 相手の名前は、`at` があれば `size` の長さの所に書く。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、開いていなければ EBADF、ソケットでなければ ENOTSOCK、伝文のソケットなら
    ///   EOPNOTSUPP、待ち受けていなければ EINVAL、接続が無く待たない印があれば EAGAIN、名前を書けなければ EFAULT か
    ///   EINVAL (受け付けた接続は閉じる)
    /// - 後: つながったソケットの記述子 @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 受け付けた接続を閉じるか、写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn accept(&mut self, fd: i32, at: Address, size: Address, flags: u32) -> Result<u64, Failure> {
        let Some(wanted) = socket::accepting(flags) else { return Err(Errno::Invalid.into()) };
        let status = if wanted.nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
        let accepted = match self.disk.files.accept(fd, status, wanted.close_on_exec) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        if at != 0 {
            let name = self.disk.files.peer_name(accepted).map_err(failure)?;
            if let Err(refused) = self.write_address(&name, at, size) {
                self.disk.files.close(accepted).map_err(failure)?;
                return Err(refused);
            }
        }
        Ok(shown(accepted))
    }

    /// bind(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、番地が長すぎるか合わなければ EINVAL、読めなければ
    ///   EFAULT、名前が使われていれば EADDRINUSE、名前が付いていれば EINVAL
    /// - 後: 名前が付いて 0 @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばすか、節を作って消した後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn bind(&mut self, fd: i32, at: Address, length: u32) -> Result<u64, Failure> {
        self.disk.files.socket_kind(fd).map_err(failure)?;
        let address = self.address(at, length)?;
        let name = match socket::binding(&address)? {
            None => SocketName::Any,
            Some(Name::Abstract(name)) => SocketName::Abstract(name),
            Some(Name::Path(name)) => SocketName::File(name),
        };
        done(self.disk.files.bind(fd, name))
    }

    /// getsockname(2) と getpeername(2): `at` に名前を、`size` に名前の全体の長さを書く。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、相手を聞いてつながったことが無ければ ENOTCONN、
    ///   長さの欄を読めず書けなければ EFAULT、長さが負なら EINVAL
    /// - 後: `at` に入るだけの名前を写し、0 @test(processes_behave_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Side, i32, Address, Address) -> Result<u64, Failure>)]
    pub(super) fn socket_named(&mut self, side: Side, fd: i32, at: Address, size: Address) -> Result<u64, Failure> {
        let name = match side {
            Side::Own => self.disk.files.socket_name(fd),
            Side::Peer => self.disk.files.peer_name(fd),
        }
        .map_err(failure)?;
        self.write_address(&name, at, size).map(|()| 0)
    }

    /// `name` の番地を `at` に `size` の長さまで写し、`size` に全体の長さを書く。
    ///
    /// # 契約
    /// - 拒む: 長さの欄を読めず書けなければ EFAULT、長さが負なら EINVAL
    /// - 後: 写した @test(processes_behave_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &[u8], Address, Address) -> Result<(), Failure>)]
    fn write_address(&mut self, name: &[u8], at: Address, size: Address) -> Result<(), Failure> {
        let mut room = [0; 4];
        if self.memory.copy_in(size, &mut room)? < room.len() {
            return Err(Errno::BadAddress.into());
        }
        let Ok(room) = usize::try_from(i32::from_le_bytes(room)) else { return Err(Errno::Invalid.into()) };
        let family = u16::try_from(socket::LOCAL).map_err(|_| state("家族の番号"))?;
        let address = [family.to_le_bytes().as_slice(), name].concat();
        let shown = address.get(..address.len().min(room)).ok_or_else(|| state("番地の長さ"))?;
        if self.memory.copy_out(at, shown)? < shown.len() {
            return Err(Errno::BadAddress.into());
        }
        let length = u32::try_from(address.len()).map_err(|_| state("番地の長さ"))?.to_le_bytes();
        if self.memory.copy_out(size, &length)? < length.len() { Err(Errno::BadAddress.into()) } else { Ok(()) }
    }

    /// socketcall(2): 呼び出し `operation` の引数は `at` に 32 ビットずつ並ぶ。
    ///
    /// # 契約
    /// - 拒む: 無い呼び出しなら EINVAL、`socket`・`bind`・`connect`・`listen`・`accept`・`accept4`・`getsockname`・`getpeername`・`socketpair`・`send`・`recv`・`sendto`・`recvfrom`・`shutdown` の他は扱わない使い方、引数を読めなければ EFAULT、他は呼び出しの理由
    /// - 後: 呼び出しの答え @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 呼び出しの失敗と同じ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address) -> Result<u64, Failure>)]
    pub(super) fn socket_call(&mut self, operation: u32, at: Address) -> Result<u64, Failure> {
        if operation == 0 || operation > LAST_OPERATION {
            return Err(Errno::Invalid.into());
        }
        let count = match operation {
            LISTEN | SHUTDOWN => 8,
            MAKE | BIND | CONNECT | ACCEPT | NAME | PEER_NAME => 12,
            PAIR | ACCEPT_WITH | SEND | RECEIVE => 16,
            SEND_TO | RECEIVE_FROM => 24,
            _ => return Err(Failure::Unsupported(Case::SocketOperation)),
        };
        let mut words = [0; 24];
        let wanted = words.get_mut(..count).ok_or_else(|| state("引数の長さ"))?;
        if self.memory.copy_in(at, wanted)? < count {
            return Err(Errno::BadAddress.into());
        }
        let mut arguments = [0u32; 6];
        let (quads, _) = words.as_chunks::<4>();
        for (argument, quad) in arguments.iter_mut().zip(quads) {
            *argument = u32::from_le_bytes(*quad);
        }
        let [first, second, third, fourth, fifth, sixth] = arguments;
        match operation {
            MAKE => self.socket(first, second, third),
            PAIR => self.socket_pair(Asked { domain: first, kind: second, protocol: third }, fourth.into()),
            BIND => self.bind(first.cast_signed(), second.into(), third),
            LISTEN => self.listen(first.cast_signed(), second),
            ACCEPT => self.accept(first.cast_signed(), second.into(), third.into(), 0),
            ACCEPT_WITH => self.accept(first.cast_signed(), second.into(), third.into(), fourth),
            NAME => self.socket_named(Side::Own, first.cast_signed(), second.into(), third.into()),
            PEER_NAME => self.socket_named(Side::Peer, first.cast_signed(), second.into(), third.into()),
            SEND => self.send_to(first.cast_signed(), (second.into(), third.into()), fourth, (0, 0)),
            RECEIVE => self.receive_from(first.cast_signed(), (second.into(), third.into()), fourth, (0, 0)),
            SEND_TO => self.send_to(first.cast_signed(), (second.into(), third.into()), fourth, (fifth.into(), sixth.into())),
            RECEIVE_FROM => self.receive_from(first.cast_signed(), (second.into(), third.into()), fourth, (fifth.into(), sixth.into())),
            SHUTDOWN => self.shutdown(first.cast_signed(), second),
            _ => self.connect(first.cast_signed(), second.into(), third),
        }
    }
}
