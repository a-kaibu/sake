//! 待ち受け、名前の読み書き、socketcall の振り分け。

use super::*;
use crate::end::state;
use sake_files::{Endpoint, Refusal, Shut, SocketName, Status};
use sake_linux_core::errno::Errno;
use sake_linux_core::netlink;
use sake_linux_core::socket::{self, Asked, Name};
use crate::calls::files::{done, failure, shown};
use super::{local_address, LAST_OPERATION, SEND_MESSAGES, MAKE, BIND, LISTEN, ACCEPT, SEND, RECEIVE, SEND_TO, RECEIVE_FROM, SHUTDOWN, WRITE_SETTING, READ_SETTING, SEND_MESSAGE, RECEIVE_MESSAGE, ACCEPT_WITH, NAME, PEER_NAME, CONNECT, PAIR, Side};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// shutdown(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ソケットでなければ ENOTSOCK、向きが 2 を超えれば EINVAL、待ち受けていれば扱わない使い方
    /// - 後: 0 @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn shutdown(&mut self, fd: i32, how: u32) -> Result<u64, Failure> {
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
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn listen(&mut self, fd: i32, backlog: u32) -> Result<u64, Failure> {
        done(if self.disk.files.internet_endpoint(fd).is_some() { self.disk.files.internet_listen(fd, backlog) } else { self.disk.files.listen(fd, backlog) })
    }

    /// accept4(2): 相手の名前は、`at` があれば `size` の長さの所に書く。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、開いていなければ EBADF、ソケットでなければ ENOTSOCK、伝文のソケットなら
    ///   EOPNOTSUPP、待ち受けていなければ EINVAL、接続が無く待たない印があれば EAGAIN、名前を書けなければ EFAULT か
    ///   EINVAL (受け付けた接続は閉じる)
    /// - 後: つながったソケットの記述子 @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, i32, Address, Address, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn accept(&mut self, fd: i32, at: Address, size: Address, flags: u32) -> Result<u64, Failure> {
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
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばすか、節を作って消した後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn bind(&mut self, fd: i32, at: Address, length: u32) -> Result<u64, Failure> {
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
    #[flux_rs::spec(fn(&mut Self, Side, i32, Address, Address) -> Result<u64, Failure>)]
    pub(in crate::calls) fn socket_named(&mut self, side: Side, fd: i32, at: Address, size: Address) -> Result<u64, Failure> {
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
    pub(super) fn write_local(&mut self, name: &[u8], at: Address, size: Address) -> Result<(), Failure> {
        self.write_address(&local_address(name)?, at, size)
    }

    /// 番地 `address` を `at` に `size` の長さまで写し、`size` に全体の長さを書く。
    ///
    /// # 契約
    /// - 拒む: 長さの欄を読めず書けなければ EFAULT、長さが負なら EINVAL
    /// - 後: 写した @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, &[u8], Address, Address) -> Result<(), Failure>)]
    pub(super) fn write_address(&mut self, address: &[u8], at: Address, size: Address) -> Result<(), Failure> {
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
    /// - 失敗: 変えうる self.disk, self.memory — 呼び出しの失敗と同じ
    #[flux_rs::spec(fn(&mut Self, u32, Address) -> Result<u64, Failure>)]
    pub(in crate::calls) fn socket_call(&mut self, operation: u32, at: Address) -> Result<u64, Failure> {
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
