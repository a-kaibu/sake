//! ソケットを作り、相手につなぎ、設定を読み書きする。

use super::*;
use crate::end::state;
use sake_files::{Endpoint, Family, Group, Joining, Refusal, RouteKind, SocketKind, SocketName, Status};
use sake_linux_core::errno::Errno;
use sake_linux_core::netlink;
use sake_linux_core::socket::{self, Asked, Kind, Name, Peer, Setting};
use sake_linux_core::userns::Global;
use crate::calls::files::{done, failure, refused, shown};
use super::{STORAGE, unix_level, socket_kind};
use super::tcp::{foreign, tcp_only};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// socket(2)。
    ///
    /// # 契約
    /// - 拒む: 引数が合わなければその理由、AF_UNIX の他の家族は扱わない使い方、記述子が空いていなければ EMFILE
    /// - 後: 繋がっていないソケットの記述子 @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn socket(&mut self, domain: u32, kind: u32, protocol: u32) -> Result<u64, Failure> {
        let asked = Asked { domain, kind, protocol };
        if domain == netlink::FAMILY {
            return self.route_socket(asked);
        }
        if domain == socket::INTERNET {
            let Some(made) = socket::internet(asked, self.identity().superuser())? else { return Err(Failure::Unsupported(Case::SocketFamily)) };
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
    /// - 失敗: 変えうる self.memory — 番号を書いた後で断る (Linux と同じ)
    #[flux_rs::spec(fn(&mut Self, Asked, Address) -> Result<u64, Failure>)]
    pub(in crate::calls) fn socket_pair(&mut self, asked: Asked, at: Address) -> Result<u64, Failure> {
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
            let made = socket::internet(asked, self.identity().superuser())?;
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
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, Address, u32) -> Result<Vec<u8>, Failure>)]
    pub(in crate::calls) fn address(&mut self, at: Address, length: u32) -> Result<Vec<u8>, Failure> {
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
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばすか、たどったリンクの読んだ時刻を残した後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn connect(&mut self, fd: i32, at: Address, length: u32) -> Result<u64, Failure> {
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
    pub(super) fn joined(&mut self, fd: i32, name: SocketName<'_>) -> Result<u64, Failure> {
        match self.disk.files.connect(fd, name) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(fd, 0)?),
            other => done(other),
        }
    }

    /// `AF_INET` の流れのソケットの記述子か。
    pub(in crate::calls) fn internet_stream(&self, fd: i32) -> bool {
        self.disk.files.internet_endpoint(fd).is_some() && !self.datagrams(fd)
    }

    /// getsockopt(2) の `SOL_SOCKET` の設定。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ ENOTSOCK、知らない階層か設定なら扱わない使い方、長さが負なら EINVAL、写せなければ EFAULT
    /// - 後: 呼び手の置き場の長さと 4 の短い方まで値を書き、書いた長さを答える @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 失敗を知らせたことにした後で写せない
    #[flux_rs::spec(fn(&mut Self, i32, (u32, u32), Piece) -> Result<u64, Failure>)]
    pub(in crate::calls) fn read_setting(&mut self, fd: i32, (level, name): (u32, u32), (value, size): Piece) -> Result<u64, Failure> {
        let facts = self.disk.files.socket_facts(fd).map_err(failure)?;
        unix_level(facts.family, level)?;
        if foreign(facts, level) {
            return Err(Errno::NotSupported.into());
        }
        let level = socket::level(level);
        let Some((level, setting)) = level.and_then(|level| Some((level, socket::setting(level, name)?))) else { return Err(Failure::Unsupported(Case::SocketOperation)) };
        if setting == Setting::Reports && facts.family != Family::Internet {
            return Err(Errno::NotSupported.into());
        }
        if let Setting::Tcp(_) = setting {
            tcp_only(facts, Errno::NotSupported)?;
        }
        let mut room = [0; 4];
        if self.memory.copy_in(size, &mut room)? < room.len() {
            return Err(Errno::BadAddress.into());
        }
        let answer = match setting {
            Setting::Peer => return self.read_peer(fd, (value, size), i32::from_le_bytes(room)),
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
            Setting::KeepAlive => u32::from(facts.keepalive),
            Setting::ReusePort => u32::from(facts.group != Group::Alone),
            Setting::Reports => u32::from(facts.reports),
            Setting::Tcp(option) => self.tcp_setting(fd, option)?,
        };
        let length = socket::setting_length(level, i32::from_le_bytes(room), answer)?;
        let bytes = answer.to_le_bytes();
        self.answer_setting((value, size), bytes.get(..length).ok_or_else(|| state("設定の長さ"))?)
    }

    /// `SO_PEERCRED`: 相手の資格を、呼び手の置き場に入るだけ書く。
    fn read_peer(&mut self, fd: i32, (value, size): Piece, room: i32) -> Result<u64, Failure> {
        let peer = self.disk.files.peer_credentials(fd).map_err(failure)?;
        let view = self.view();
        let pids = self.pids();
        let record = socket::peer_record(peer.map(|peer| (pids.shown(peer.process).number(), view.users.seen(Global::new(peer.identity.user)), view.groups.seen(Global::new(peer.identity.group)))));
        let length = socket::peer_length(room)?;
        self.answer_setting((value, size), record.get(..length).ok_or_else(|| state("資格の長さ"))?)
    }

    /// `getsockopt` の値と、書いた長さを書く。
    fn answer_setting(&mut self, (value, size): Piece, shown: &[u8]) -> Result<u64, Failure> {
        if self.memory.copy_out(value, shown)? < shown.len() {
            return Err(Errno::BadAddress.into());
        }
        let written = u32::try_from(shown.len()).map_err(|_| state("設定の長さ"))?.to_le_bytes();
        if self.memory.copy_out(size, &written)? < written.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// setsockopt(2) の `SOL_SOCKET` の設定。
    ///
    /// # 契約
    /// - 拒む: ソケットでなければ ENOTSOCK、知らない階層か設定なら扱わない使い方、聞くだけの設定なら ENOPROTOOPT、
    ///   長さが 4 より短ければ EINVAL、読めなければ EFAULT
    /// - 後: 0 でない値は頼んだことになる @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で止まる
    #[flux_rs::spec(fn(&mut Self, i32, (u32, u32), (Address, u32)) -> Result<u64, Failure>)]
    pub(in crate::calls) fn write_setting(&mut self, fd: i32, (level, name): (u32, u32), (value, length): (Address, u32)) -> Result<u64, Failure> {
        let facts = self.disk.files.socket_facts(fd).map_err(failure)?;
        unix_level(facts.family, level)?;
        if foreign(facts, level) {
            return Err(Errno::NoSuchOption.into());
        }
        match socket::level(level).and_then(|level| socket::setting(level, name)) {
            Some(Setting::Reuse) => {
                if length.cast_signed() < 4 {
                    return Err(Errno::Invalid.into());
                }
                let asked = self.address(value, 4)? != [0; 4];
                done(self.disk.files.set_reuse(fd, asked))
            }
            Some(Setting::KeepAlive) => {
                if length.cast_signed() < 4 {
                    return Err(Errno::Invalid.into());
                }
                let asked = self.address(value, 4)? != [0; 4];
                done(self.disk.files.set_keepalive(fd, asked))
            }
            Some(Setting::ReusePort) => {
                if length.cast_signed() < 4 {
                    return Err(Errno::Invalid.into());
                }
                let asked = self.address(value, 4)? != [0; 4];
                // (組を持てるのは AF_INET だけ。他は、抜ける頼みだけを受ける)
                if asked && facts.family != Family::Internet {
                    return Err(Errno::NotSupported.into());
                }
                done(self.disk.files.set_port_group(fd, if asked { Joining::Join } else { Joining::Leave }))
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
            Some(Setting::Tcp(option)) => {
                tcp_only(facts, Errno::NoSuchOption)?;
                if length.cast_signed() < 4 {
                    return Err(Errno::Invalid.into());
                }
                let given = self.address(value, 4)?;
                let given = i32::from_le_bytes(given.try_into().map_err(|_| state("設定の値の長さ"))?);
                self.set_tcp_setting(fd, option, option.accepted(given)?)
            }
            Some(Setting::Error | Setting::Kind | Setting::Domain | Setting::Protocol | Setting::Listening | Setting::Peer) => Err(Errno::NoSuchOption.into()),
            None => Err(Failure::Unsupported(Case::SocketOperation)),
        }
    }
}
