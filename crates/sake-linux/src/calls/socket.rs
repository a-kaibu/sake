//! ソケットの呼び出し。判断は `sake_linux_core::socket`、状態は `sake_files` が持つ。

use crate::end::state;
use sake_files::{Refusal, SocketKind, SocketName, Status};
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::{self, Asked, Kind, Name, Peer};

use super::files::{done, failure, shown};
use super::*;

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
    ///   その理由、AF_UNIX の流れの他は扱わない使い方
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
        match made.kind {
            Kind::Stream => {}
            Kind::Datagram | Kind::Packet => return Err(Failure::Unsupported(Case::SocketOperation)),
        }
        let status = if made.nonblocking { Status::default().with(Status::NONBLOCK) } else { Status::default() };
        self.disk.files.socket_pair(status, made.close_on_exec).map_err(failure)?;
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
            Peer::Nobody => Ok(0),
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
    /// - 拒む: 無い呼び出しなら EINVAL、`socket`・`bind`・`connect`・`listen`・`accept`・`accept4`・`getsockname`・`getpeername`・`socketpair` の他は扱わない使い方、引数を読めなければ EFAULT、他は呼び出しの理由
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
            LISTEN => 8,
            MAKE | BIND | CONNECT | ACCEPT | NAME | PEER_NAME => 12,
            PAIR | ACCEPT_WITH => 16,
            _ => return Err(Failure::Unsupported(Case::SocketOperation)),
        };
        let mut words = [0; 16];
        let wanted = words.get_mut(..count).ok_or_else(|| state("引数の長さ"))?;
        if self.memory.copy_in(at, wanted)? < count {
            return Err(Errno::BadAddress.into());
        }
        let [a0, a1, a2, a3, b0, b1, b2, b3, c0, c1, c2, c3, d0, d1, d2, d3] = words;
        let [first, second, third, fourth] = [[a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]].map(u32::from_le_bytes);
        match operation {
            MAKE => self.socket(first, second, third),
            PAIR => self.socket_pair(Asked { domain: first, kind: second, protocol: third }, fourth.into()),
            BIND => self.bind(first.cast_signed(), second.into(), third),
            LISTEN => self.listen(first.cast_signed(), second),
            ACCEPT => self.accept(first.cast_signed(), second.into(), third.into(), 0),
            ACCEPT_WITH => self.accept(first.cast_signed(), second.into(), third.into(), fourth),
            NAME => self.socket_named(Side::Own, first.cast_signed(), second.into(), third.into()),
            PEER_NAME => self.socket_named(Side::Peer, first.cast_signed(), second.into(), third.into()),
            _ => self.connect(first.cast_signed(), second.into(), third),
        }
    }
}
