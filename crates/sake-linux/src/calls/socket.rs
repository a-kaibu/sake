//! ソケットの呼び出し。判断は `sake_linux_core::socket`、状態は `sake_files` が持つ。

use crate::end::state;
use sake_files::{Path, SocketKind, Status};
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
/// `socketcall` の `connect`。
const CONNECT: u32 = 3;
/// `socketcall` の `socketpair`。
const PAIR: u32 = 8;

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
        let mut address = [0; STORAGE];
        let Ok(length) = usize::try_from(length) else { return Err(Errno::Invalid.into()) };
        let Some(given) = address.get_mut(..length) else { return Err(Errno::Invalid.into()) };
        if self.memory.copy_in(at, given)? < length {
            return Err(Errno::BadAddress.into());
        }
        let kind = socket_kind(self.disk.files.socket_kind(fd).map_err(failure)?);
        let Some(given) = address.get(..length) else { return Err(Errno::Invalid.into()) };
        match socket::peer(kind, given)? {
            Peer::Nobody => Ok(0),
            // (ファイルの無い名前を持つソケットは、まだ作れないので、待っている相手は居ない)
            Peer::Named(Name::Abstract(_)) => Err(Errno::ConnectionRefused.into()),
            Peer::Named(Name::Path(name)) => done(self.disk.files.connect(Path::here(name))),
        }
    }

    /// socketcall(2): 呼び出し `operation` の引数は `at` に 32 ビットずつ並ぶ。
    ///
    /// # 契約
    /// - 拒む: 無い呼び出しなら EINVAL、`socket` と `connect` と `socketpair` の他は扱わない使い方、引数を読めなければ EFAULT、他は呼び出しの理由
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
            MAKE | CONNECT => 12,
            PAIR => 16,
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
            _ => self.connect(first.cast_signed(), second.into(), third),
        }
    }
}
