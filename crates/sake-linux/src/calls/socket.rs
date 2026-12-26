//! ソケットの呼び出し。判断は `sake_linux_core::socket`、状態は `sake_files` が持つ。

use sake_mem::guest::len64;
use crate::end::state;
use sake_files::{Endpoint, Family, Reception, Refusal, RouteKind, Shut, SocketKind, SocketName, Status};
use sake_linux_core::errno::Errno;
use sake_linux_core::netlink;
use sake_linux_core::socket::{self, Asked, Kind, Message, Name, Peer, Setting};

use super::files::{done, failure, refused, shown};
use sake_cpu::alu::low32;
use super::*;

/// 一度に送り受けする長さの上限 (これより長い送りは、持てる量を超える)。
const MOST_SENT: u64 = 1 << 20;

/// 受けた伝文の答え。
pub(super) struct Got {
    /// 呼び出しの答えにする長さ。
    pub(super) length: u64,
    /// 送り手の名前。無ければ空。
    pub(super) from: Vec<u8>,
    /// 入らない分を捨てた。
    pub(super) truncated: bool,
}

/// `msghdr` の欄。
struct Header {
    name: Address,
    name_length: u32,
    pieces: Vec<Piece>,
    control_length: u64,
}

/// 並びの長さの合計。
fn total(pieces: &[Piece]) -> u64 {
    pieces.iter().fold(0, |sum, (_, length)| sum.saturating_add(*length))
}

/// 伝文のソケットの送り受けの旗。帯の外 (`MSG_OOB`) は EOPNOTSUPP、他の知らない旗は扱わない使い方。
fn datagram_message(flags: u32) -> Result<Message, Failure> {
    if flags & OUT_OF_BAND != 0 {
        return Err(Errno::NotSupported.into());
    }
    socket::message(flags).ok_or(Failure::Unsupported(Case::SocketOperation))
}

/// `AF_UNIX` の名前の `sockaddr_un`。
fn local_address(name: &[u8]) -> Result<Vec<u8>, Failure> {
    let family = u16::try_from(socket::LOCAL).map_err(|_| state("家族の番号"))?;
    Ok([family.to_le_bytes().as_slice(), name].concat())
}

/// TCP の送り受けの旗。
const fn internet_message(flags: u32) -> Result<Message, Failure> {
    match socket::message(flags) {
        Some(message) if !message.whole => Ok(message),
        Some(_) | None => Err(Failure::Unsupported(Case::SocketOperation)),
    }
}

/// 送り受けする内容を置く所。
fn room(length: u64) -> Result<Vec<u8>, Failure> {
    let size = usize::try_from(length.min(MOST_SENT)).map_err(|_| state("送り受けする長さ"))?;
    Ok(vec![0; size])
}
/// `msghdr` の欄の数。
const HEADER_FIELDS: usize = 7;
/// `msg_controllen` の欄の番号。
const CONTROL_LENGTH_FIELD: u64 = 5;
/// `msg_flags` の欄の番号。
const FLAGS_FIELD: u64 = 6;
/// 出力の旗の MSG_TRUNC。
const TRUNCATED: u32 = 0x20;
/// 一度の呼び出しの並びの数の上限 (`UIO_MAXIOV`)。
const MOST_PIECES: u64 = 1024;
/// MSG_OOB。
const OUT_OF_BAND: u32 = 1;
/// `msg_namelen` を切る長さ ([`STORAGE`])。
const STORAGE_LENGTH: u32 = 128;
/// `connect` の番地の長さの上限 (`sockaddr_storage`。超えると EINVAL)。
const STORAGE: usize = 128;
/// `socketcall` の番号の上限 (`SYS_SENDMMSG`)。
const LAST_OPERATION: u32 = 20;
/// `socketcall` の `sendmmsg`。
const SEND_MESSAGES: u32 = 20;
/// MSG_DONTWAIT。
const DONT_WAIT: u32 = 0x40;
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
/// `socketcall` の `setsockopt`。
const WRITE_SETTING: u32 = 14;
/// `socketcall` の `getsockopt`。
const READ_SETTING: u32 = 15;
/// `socketcall` の `sendmsg`。
const SEND_MESSAGE: u32 = 16;
/// `socketcall` の `recvmsg`。
const RECEIVE_MESSAGE: u32 = 17;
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
        let asked = Asked { domain, kind, protocol };
        if domain == netlink::FAMILY {
            return self.route_socket(asked);
        }
        if domain == socket::INTERNET {
            let Some(made) = socket::internet(asked, self.thread.identity().user == 0)? else { return Err(Failure::Unsupported(Case::SocketFamily)) };
            let status = if made.nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
            let opened = if made.kind == Kind::Datagram { self.disk.files.datagram_socket(status, made.close_on_exec) } else { self.disk.files.internet_socket(status, made.close_on_exec) };
            return opened.map(shown).map_err(failure);
        }
        let Some(made) = socket::made(asked)? else { return Err(Failure::Unsupported(Case::SocketFamily)) };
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
        if asked.domain == socket::INTERNET {
            // (組は作れない。作れないソケットの理由が先)
            let made = socket::internet(asked, self.thread.identity().user == 0)?;
            return Err(if made.is_some() { Errno::NotSupported.into() } else { Failure::Unsupported(Case::SocketFamily) });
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
    pub(super) fn address(&mut self, at: Address, length: u32) -> Result<Vec<u8>, Failure> {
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
        if self.disk.files.routing(fd) {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        if self.disk.files.internet_endpoint(fd).is_some() {
            if self.datagrams(fd) {
                let to = if socket::unspecified(&address) { None } else {
                    let (address, port) = socket::internet_peer(&address)?;
                    Some(Endpoint { address, port })
                };
                return done(self.disk.files.datagram_connect(fd, to));
            }
            return self.internet_connect(fd, &address);
        }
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

    /// `AF_INET` の流れのソケットの記述子か。
    fn internet_stream(&self, fd: i32) -> bool {
        self.disk.files.internet_endpoint(fd).is_some() && !self.datagrams(fd)
    }

    /// getsockopt(2) の `SOL_SOCKET` の設定。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ ENOTSOCK、知らない階層か設定なら扱わない使い方、長さが負なら EINVAL、写せなければ EFAULT
    /// - 後: 呼び手の置き場の長さと 4 の短い方まで値を書き、書いた長さを答える @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 失敗を知らせたことにした後で写せない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, (u32, u32), Piece) -> Result<u64, Failure>)]
    pub(super) fn read_setting(&mut self, fd: i32, (level, name): (u32, u32), (value, size): Piece) -> Result<u64, Failure> {
        let level = socket::level(level);
        let facts = self.disk.files.socket_facts(fd).map_err(failure)?;
        let Some((level, setting)) = level.and_then(|level| Some((level, socket::setting(level, name)?))) else { return Err(Failure::Unsupported(Case::SocketOperation)) };
        if setting == Setting::Reports && facts.family != Family::Internet {
            return Err(Errno::NotSupported.into());
        }
        let mut room = [0; 4];
        if self.memory.copy_in(size, &mut room)? < room.len() {
            return Err(Errno::BadAddress.into());
        }
        let answer = match setting {
            Setting::Error => match self.disk.files.socket_fault(fd).map_err(failure)? {
                Some(refusal) => refused(refusal).number(),
                None => 0,
            },
            Setting::Kind => match (facts.family, facts.kind) {
                (Family::Route(RouteKind::Raw), _) => 3,
                (_, SocketKind::Stream) => 1,
                (_, SocketKind::Datagram) => 2,
                (_, SocketKind::Packet) => 5,
            },
            Setting::Domain => match facts.family {
                Family::Local => 1,
                Family::Internet => 2,
                Family::Route(_) => netlink::FAMILY,
            },
            Setting::Protocol => match facts.family {
                Family::Local | Family::Route(_) => 0,
                Family::Internet => if facts.kind == SocketKind::Datagram { 17 } else { 6 },
            },
            Setting::Listening => u32::from(facts.listening),
            Setting::Reuse => u32::from(facts.reuse),
            Setting::Reports => u32::from(facts.reports),
        };
        let length = socket::setting_length(level, i32::from_le_bytes(room), answer)?;
        let bytes = answer.to_le_bytes();
        let shown = bytes.get(..length).ok_or_else(|| state("設定の長さ"))?;
        if self.memory.copy_out(value, shown)? < shown.len() {
            return Err(Errno::BadAddress.into());
        }
        let written = u32::try_from(length).map_err(|_| state("設定の長さ"))?.to_le_bytes();
        if self.memory.copy_out(size, &written)? < written.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// setsockopt(2) の `SOL_SOCKET` の設定。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ ENOTSOCK、知らない階層か設定なら扱わない使い方、聞くだけの設定なら ENOPROTOOPT、
    ///   長さが 4 より短ければ EINVAL、読めなければ EFAULT
    /// - 後: 0 でない値は頼んだことになる @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, (u32, u32), (Address, u32)) -> Result<u64, Failure>)]
    pub(super) fn write_setting(&mut self, fd: i32, (level, name): (u32, u32), (value, length): (Address, u32)) -> Result<u64, Failure> {
        self.disk.files.socket_facts(fd).map_err(failure)?;
        match socket::level(level).and_then(|level| socket::setting(level, name)) {
            Some(Setting::Reuse) => {
                if length.cast_signed() < 4 {
                    return Err(Errno::Invalid.into());
                }
                let asked = self.address(value, 4)? != [0; 4];
                done(self.disk.files.set_reuse(fd, asked))
            }
            Some(Setting::Reports) => {
                if length.cast_signed() < 0 {
                    return Err(Errno::Invalid.into());
                }
                // (4 バイトに足りなければ 1 バイト、0 なら値は 0)
                let width = if length >= 4 { 4 } else { u32::from(length > 0) };
                let asked = self.address(value, width)?.iter().any(|byte| *byte != 0);
                done(self.disk.files.set_reports(fd, asked))
            }
            Some(Setting::Error | Setting::Kind | Setting::Domain | Setting::Protocol | Setting::Listening) => Err(Errno::NoSuchOption.into()),
            None => Err(Failure::Unsupported(Case::SocketOperation)),
        }
    }

    /// `AF_INET` の `connect`。
    fn internet_connect(&mut self, fd: i32, address: &[u8]) -> Result<u64, Failure> {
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、途中まで送って待つ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<u64, Failure>)]
    pub(super) fn send_internet(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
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
    fn receive_internet(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
        let mut data = room(total(pieces))?;
        let count = match self.disk.files.internet_receive(fd, &mut data, message.peek) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, u32, Piece) -> Result<u64, Failure>)]
    pub(super) fn send_to(&mut self, fd: i32, (start, length): Piece, flags: u32, (to, to_length): Piece) -> Result<u64, Failure> {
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], bool, Message) -> Result<u64, Failure>)]
    fn send_stream(&mut self, fd: i32, pieces: &[Piece], addressed: bool, message: Message) -> Result<u64, Failure> {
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 残っていた失敗を忘れるか、スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Option<&[u8]>, bool) -> Result<u64, Failure>)]
    pub(super) fn send_datagram(&mut self, fd: i32, pieces: &[Piece], to: Option<&[u8]>, dontwait: bool) -> Result<u64, Failure> {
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<Got, Failure>)]
    pub(super) fn receive_datagram(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<Got, Failure> {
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
    fn send_udp(&mut self, fd: i32, pieces: &[Piece], to: Option<&[u8]>) -> Result<u64, Failure> {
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
    fn receive_udp(&mut self, fd: i32, data: &mut [u8], pieces: &[Piece], message: Message) -> Result<Got, Failure> {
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

    /// 流れのソケットの送り受けの旗を読む。伝文のソケットと扱わない旗は扱わない使い方。
    fn stream_message(&self, fd: i32, flags: u32) -> Result<Message, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        match (kind, socket::message(flags)) {
            (SocketKind::Stream, Some(message)) if !message.whole => Ok(message),
            (SocketKind::Stream | SocketKind::Datagram | SocketKind::Packet, _) => Err(Failure::Unsupported(Case::SocketOperation)),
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
        if self.internet_stream(fd) {
            let message = internet_message(flags)?;
            let got = self.receive_internet(fd, &[(start, length)], message)?;
            // (TCP は送り手の番地を答えない)
            if from != 0 {
                self.write_length(size, 0)?;
            }
            return Ok(got);
        }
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
        let got = self.receive_stream(fd, &[(start, length)], message)?;
        if from != 0 {
            let name = self.disk.files.peer_name(fd).map_err(failure)?;
            // (送り手に名前が無いか、何も受けなければ、長さは 0)
            if name.is_empty() || got == 0 {
                self.write_length(size, 0)?;
            } else {
                self.write_local(&name, from, size)?;
            }
        }
        Ok(got)
    }

    /// 流れのソケットから `pieces` へ受ける。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ EINVAL、何も無くて待たないなら EAGAIN、写せなければ EFAULT
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], Message) -> Result<u64, Failure>)]
    fn receive_stream(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
        if self.disk.files.socket_piece(fd).is_none() {
            return Err(Errno::Invalid.into());
        }
        let asked = total(pieces);
        if asked == 0 {
            // (何も受けない呼び出しも、内容が無ければ待つ)
            return match self.disk.files.look(fd, &mut [0]) {
                Ok(_) => Ok(0),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => Err(Errno::Again.into()),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(fd, 0)?),
                Err(other) => Err(failure(other)),
            };
        }
        if !message.peek {
            return self.read_pipe(fd, pieces, message.nonblocking);
        }
        let mut data = room(asked)?;
        let count = match self.disk.files.peek(fd, &mut data) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if message.nonblocking => return Err(Errno::Again.into()),
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        self.scatter(data.get(..count).ok_or_else(|| state("見た長さ"))?, pieces)?;
        Ok(len64(count))
    }

    /// `data` を `pieces` の順に写す。
    ///
    /// # 契約
    /// - 拒む: 写せなければ EFAULT
    /// - 後: 写した @test(processes_behave_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &[u8], &[Piece]) -> Result<(), Failure>)]
    pub(super) fn scatter(&mut self, data: &[u8], pieces: &[Piece]) -> Result<(), Failure> {
        let mut rest = data;
        for &(start, length) in pieces {
            let count = usize::try_from(length.min(len64(rest.len()))).map_err(|_| state("写す長さ"))?;
            let (piece, after) = rest.split_at_checked(count).ok_or_else(|| state("写す長さ"))?;
            if self.memory.copy_out(start, piece)? < piece.len() {
                return Err(Errno::BadAddress.into());
            }
            rest = after;
        }
        Ok(())
    }

    /// `msghdr` を読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、名前の長さが負なら EINVAL、並びが 1024 を超えれば EMSGSIZE、補助の内容を送るのは扱わない使い方
    /// - 後: 欄の値 @test(processes_behave_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address) -> Result<Header, Failure>)]
    fn header(&mut self, fd: i32, at: Address) -> Result<Header, Failure> {
        let mut bytes = vec![0; self.abi.word().saturating_mul(HEADER_FIELDS)];
        if self.memory.copy_in(at, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let words = self.abi.decode(&bytes);
        let &[name, name_length, table, count, _, control_length, _] = words.as_slice() else { return Err(state("msghdr の欄").into()) };
        let name_length = if name == 0 { 0 } else { low32(name_length).cast_signed() };
        let Ok(name_length) = u32::try_from(name_length) else { return Err(Errno::Invalid.into()) };
        if count > MOST_PIECES {
            return Err(Errno::MessageTooLong.into());
        }
        let descriptor = u32::try_from(fd).map_err(|_| state("記述子"))?;
        let pieces = self.pieces(descriptor, table, count)?;
        Ok(Header { name, name_length, pieces, control_length })
    }

    /// sendmsg(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、[`Service::header`] と送りの理由、補助の内容を
    ///   添えるのは扱わない使い方
    /// - 後: 送った長さ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — SIGPIPE を送るか、スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn send_message(&mut self, fd: i32, at: Address, flags: u32) -> Result<u64, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        let header = self.header(fd, at)?;
        if header.control_length != 0 {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        let address = if header.name_length == 0 { None } else { Some(self.address(header.name, header.name_length.min(STORAGE_LENGTH))?) };
        if self.internet_stream(fd) {
            let message = internet_message(flags)?;
            return self.send_internet(fd, &header.pieces, message);
        }
        match kind {
            SocketKind::Datagram => {
                let message = datagram_message(flags)?;
                self.send_datagram(fd, &header.pieces, address.as_deref(), message.nonblocking)
            }
            SocketKind::Stream | SocketKind::Packet => {
                let message = self.stream_message(fd, flags)?;
                self.send_stream(fd, &header.pieces, address.is_some(), message)
            }
        }
    }

    /// sendmmsg(2): `msghdr` と送った長さの欄の並びを順に送り、送れた数を答える。
    ///
    /// # 契約
    /// - 拒む: 一つ目を送れなければ、その理由 ([`Service::send_message`])
    /// - 後: 送れた分の長さの欄を書く。二つ目からは待たない @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 一つ目の失敗と同じ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, (u32, u32)) -> Result<u64, Failure>)]
    pub(super) fn send_messages(&mut self, fd: i32, at: Address, (count, flags): (u32, u32)) -> Result<u64, Failure> {
        self.disk.files.socket_kind(fd).map_err(failure)?;
        let word = len64(self.abi.word());
        // (`msghdr` の 7 欄の後に 4 バイトの長さがあり、次の組は欄の境に始まる)
        let stride = word.saturating_mul(len64(HEADER_FIELDS).saturating_add(1));
        let mut sent = 0u64;
        while sent < u64::from(count).min(MOST_PIECES) {
            let entry = at.wrapping_add(stride.saturating_mul(sent));
            let asked = if sent == 0 { flags } else { flags | DONT_WAIT };
            let length = match self.send_message(fd, entry, asked) {
                Ok(length) => low32(length),
                Err(Failure::Errno(_)) if sent > 0 => break,
                Err(failure) => return Err(failure),
            };
            let length = length.to_le_bytes();
            if self.memory.copy_out(entry.wrapping_add(word.saturating_mul(len64(HEADER_FIELDS))), &length)? < length.len() {
                return Err(Errno::BadAddress.into());
            }
            sent = sent.saturating_add(1);
        }
        Ok(sent)
    }

    /// recvmsg(2): 送り手の名前、補助の内容の長さ (何も添えないので 0)、旗を `msghdr` に書く。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、[`Service::header`] と受けの理由、書けなければ EFAULT
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn receive_message(&mut self, fd: i32, at: Address, flags: u32) -> Result<u64, Failure> {
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        let header = self.header(fd, at)?;
        let internet = self.internet_stream(fd);
        let (got, from, truncated) = match kind {
            // (TCP は送り手の番地を答えない)
            SocketKind::Stream if internet => (self.receive_internet(fd, &header.pieces, internet_message(flags)?)?, Vec::new(), false),
            SocketKind::Datagram => {
                let message = datagram_message(flags)?;
                let got = self.receive_datagram(fd, &header.pieces, message)?;
                (got.length, got.from, got.truncated)
            }
            SocketKind::Stream | SocketKind::Packet => {
                let message = self.stream_message(fd, flags)?;
                let got = self.receive_stream(fd, &header.pieces, message)?;
                let name = if header.name == 0 || got == 0 { Vec::new() } else { self.disk.files.peer_name(fd).map_err(failure)? };
                let from = if name.is_empty() { name } else { local_address(&name)? };
                (got, from, false)
            }
        };
        let word = len64(self.abi.word());
        if header.name != 0 {
            let size = at.wrapping_add(word);
            if from.is_empty() {
                self.write_length(size, 0)?;
            } else {
                self.write_address(&from, header.name, size)?;
            }
        }
        let empty = vec![0; self.abi.word()];
        let told = if truncated { TRUNCATED } else { 0 };
        for (field, bytes) in [(CONTROL_LENGTH_FIELD, empty.as_slice()), (FLAGS_FIELD, told.to_le_bytes().as_slice())] {
            if self.memory.copy_out(at.wrapping_add(word.saturating_mul(field)), bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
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
        let internet = self.disk.files.internet_endpoint(fd).is_some();
        if !internet {
            self.disk.files.socket_kind(fd).map_err(failure)?;
        }
        let datagram = internet && self.datagrams(fd);
        let shut = match how {
            0 => Shut { read: true, write: false },
            1 => Shut { read: false, write: true },
            2 => Shut { read: true, write: true },
            _ => return Err(Errno::Invalid.into()),
        };
        done(if datagram { self.disk.files.datagram_shutdown(fd, shut) } else if internet { self.disk.files.internet_shutdown(fd, shut) } else { self.disk.files.shutdown(fd, shut) })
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
        done(if self.disk.files.internet_endpoint(fd).is_some() { self.disk.files.internet_listen(fd, backlog) } else { self.disk.files.listen(fd, backlog) })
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
        let internet = self.disk.files.internet_endpoint(fd).is_some();
        let got = if internet { self.disk.files.internet_accept(fd, status, wanted.close_on_exec) } else { self.disk.files.accept(fd, status, wanted.close_on_exec) };
        let accepted = match got {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        if at != 0 {
            let written = if internet {
                let Endpoint { address, port } = self.disk.files.internet_peer(accepted).map_err(failure)?;
                self.write_address(&socket::internet_address((address, port)), at, size)
            } else {
                let name = self.disk.files.peer_name(accepted).map_err(failure)?;
                self.write_local(&name, at, size)
            };
            if let Err(refused) = written {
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
        if self.disk.files.routing(fd) {
            return self.route_bind(fd, at, length);
        }
        if self.disk.files.internet_endpoint(fd).is_some() {
            let address = self.address(at, length)?;
            let (address, port) = socket::internet_binding(&address)?;
            return done(self.disk.files.internet_bind(fd, Endpoint { address, port }));
        }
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
        if self.disk.files.routing(fd) {
            let port = match side {
                Side::Own => self.disk.files.route_name(fd).map_err(failure)?,
                // (繋いでいなければ、相手はカーネル)
                Side::Peer => 0,
            };
            return self.write_address(&netlink::address(port), at, size).map(|()| 0);
        }
        if let Some(Endpoint { address, port }) = self.disk.files.internet_endpoint(fd) {
            return match side {
                Side::Own => self.write_address(&socket::internet_address((address, port)), at, size).map(|()| 0),
                Side::Peer => {
                    let Endpoint { address, port } = self.disk.files.internet_peer(fd).map_err(failure)?;
                    self.write_address(&socket::internet_address((address, port)), at, size).map(|()| 0)
                }
            };
        }
        let name = match side {
            Side::Own => self.disk.files.socket_name(fd),
            Side::Peer => self.disk.files.peer_name(fd),
        }
        .map_err(failure)?;
        self.write_local(&name, at, size).map(|()| 0)
    }

    /// AF_UNIX の名前 `name` の番地を [`Self::write_address`] で写す。
    fn write_local(&mut self, name: &[u8], at: Address, size: Address) -> Result<(), Failure> {
        self.write_address(&local_address(name)?, at, size)
    }

    /// 番地 `address` を `at` に `size` の長さまで写し、`size` に全体の長さを書く。
    ///
    /// # 契約
    /// - 拒む: 長さの欄を読めず書けなければ EFAULT、長さが負なら EINVAL
    /// - 後: 写した @test(processes_behave_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &[u8], Address, Address) -> Result<(), Failure>)]
    fn write_address(&mut self, address: &[u8], at: Address, size: Address) -> Result<(), Failure> {
        let mut room = [0; 4];
        if self.memory.copy_in(size, &mut room)? < room.len() {
            return Err(Errno::BadAddress.into());
        }
        let Ok(room) = usize::try_from(i32::from_le_bytes(room)) else { return Err(Errno::Invalid.into()) };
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
    /// - 拒む: 無い呼び出しなら EINVAL、`socket`・`bind`・`connect`・`listen`・`accept`・`accept4`・`getsockname`・`getpeername`・`socketpair`・`send`・`recv`・`sendto`・`recvfrom`・`shutdown`・`sendmsg`・`recvmsg`・`sendmmsg` の他は扱わない使い方、引数を読めなければ EFAULT、他は呼び出しの理由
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
            READ_SETTING | WRITE_SETTING => 20,
            MAKE | BIND | CONNECT | ACCEPT | NAME | PEER_NAME | SEND_MESSAGE | RECEIVE_MESSAGE => 12,
            PAIR | ACCEPT_WITH | SEND | RECEIVE | SEND_MESSAGES => 16,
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
            WRITE_SETTING => self.write_setting(first.cast_signed(), (second, third), (fourth.into(), fifth)),
            READ_SETTING => self.read_setting(first.cast_signed(), (second, third), (fourth.into(), fifth.into())),
            SEND_MESSAGE => self.send_message(first.cast_signed(), second.into(), third),
            RECEIVE_MESSAGE => self.receive_message(first.cast_signed(), second.into(), third),
            SEND_MESSAGES => self.send_messages(first.cast_signed(), second.into(), (third, fourth)),
            _ => self.connect(first.cast_signed(), second.into(), third),
        }
    }
}
