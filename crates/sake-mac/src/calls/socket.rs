//! ソケットの呼び出し (xnu の番号 29〜32・97・98・104〜106・118・133・134)。TCP と UDP はファイルの層 (`sake-files`) の
//! 自分の機械の中のもので、番地の形と番号は [`sake_mac_core::socket`] が持つ。

use sake_core::host::{Clock, Console};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Reception, Refusal, Status};
use sake_mac_core::socket::{self, Asked, Peer, Setting};
use sake_net_core::inet::Endpoint;
use sake_net_core::local::Shut;
use sake_guestmem::region::Region;
use sake_geom::Span;
use sake_mac_core::vectors::Buffers;
use sake_process::input::Input;

use super::{Answer, DONE, Service, Stop, int, length, signed};
use crate::mman::room;
use crate::end::Case;

/// `EOPNOTSUPP` (macOS。`ENOTSUP` の 45 と違う)。
const NOT_SUPPORTED: u8 = 102;
/// `MSG_DONTWAIT`。
const DONTWAIT: u64 = 0x80;
/// `SOCK_STREAM` と `SOCK_DGRAM`。
/// 一度に受け取る長さの上限。
const MOST: u64 = 1 << 20;
const STREAM: u64 = 1;
const DATAGRAM: u64 = 2;

/// 確かめていない使い方。
const UNKNOWN: Stop = Stop::Unmeasured(Case::Socket);

/// ファイルの層が断った理由の、ソケットの呼び出しの errno。
fn refused(failure: sake_files::Failure) -> Stop {
    match failure {
        sake_files::Failure::Refused(Refusal::NotSupported) => Stop::Errno(NOT_SUPPORTED),
        other @ (sake_files::Failure::Refused(_) | sake_files::Failure::Unmeasured(_) | sake_files::Failure::Unnamed(_) | sake_files::Failure::Broken(_)) => other.into(),
    }
}

/// 待つ呼び出しを起こせる者。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Waker {
    /// 呼び出しは待たない。
    Nobody,
    /// 機械の外の相手。呼ぶ側が運ぶまで待つ。
    Outside,
}

/// ソケットの呼び出しの失敗。待たない呼び出しは `EAGAIN`。待つ呼び出しは、外の相手がいれば待ち、この一つのプロセスの中には
/// 起こす者がいなければ確かめていない使い方として止める。
fn waiting(failure: sake_files::Failure, dontwait: bool, waker: Waker) -> Stop {
    match failure {
        sake_files::Failure::Refused(Refusal::WouldBlock) if !dontwait && waker == Waker::Outside => Stop::Wait,
        sake_files::Failure::Refused(Refusal::WouldBlock) if !dontwait => UNKNOWN,
        other @ (sake_files::Failure::Refused(_) | sake_files::Failure::Unmeasured(_) | sake_files::Failure::Unnamed(_) | sake_files::Failure::Broken(_)) => refused(other),
    }
}

/// 扱う旗は `MSG_DONTWAIT` だけ。
const fn flags_known(flags: u64) -> Result<(), Stop> {
    if flags & !DONTWAIT == 0 { Ok(()) } else { Err(UNKNOWN) }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    pub(super) fn socket_call(&mut self, number: u32, [a, b, c, d, e, f]: [u64; 6]) -> Answer {
        match number {
            29 => self.receive(int(a), &Buffers::one(Span { start: b, len: c }), d, (e, f)),
            30 => self.accept(int(a), b, c),
            31 => self.peer_name(int(a), b, c),
            32 => self.own_name(int(a), b, c),
            97 => self.make(a, b, c),
            98 => self.connect(int(a), b, c),
            104 => {
                let fd = int(a);
                self.files.socket_facts(fd).map_err(refused)?;
                let to = self.address(b, c)?;
                self.files.internet_bind(fd, to).map_err(refused)?;
                Ok(DONE)
            }
            105 => self.set_option(int(a), (b, c), d, e),
            106 => {
                self.files.internet_listen(int(a), low32(b)).map_err(refused)?;
                Ok(DONE)
            }
            118 => self.get_option(int(a), (b, c), d, e),
            133 => self.send(int(a), &Buffers::one(Span { start: b, len: c }), d, (e, f)),
            134 => self.shut(int(a), int(b)),
            _ => Err(UNKNOWN),
        }
    }

    /// socket(2)。`AF_INET` の流れと伝文だけ。
    fn make(&mut self, domain: u64, kind: u64, protocol: u64) -> Answer {
        let opened = match (domain, kind, protocol) {
            (2, STREAM, 0 | 6) => self.files.internet_socket(Status::default(), false),
            (2, DATAGRAM, 0 | 17) => self.files.datagram_socket(Status::default(), false),
            _ => return Err(UNKNOWN),
        };
        Ok(signed(opened.map_err(refused)?.into()))
    }

    /// `flags` か記述子の旗で待たない呼び出しか。
    fn dontwait(&self, fd: i32, flags: u64) -> Result<bool, Stop> {
        Ok(flags & DONTWAIT != 0 || self.files.opened(fd)?.status.has(Status::NONBLOCK))
    }

    /// 流れのソケットの待つ呼び出しを起こせる者。
    fn waker(&self, fd: i32) -> Result<Waker, Stop> {
        Ok(if self.files.internet_outside(fd).map_err(refused)? { Waker::Outside } else { Waker::Nobody })
    }

    /// 流れのソケットか伝文のソケットか。
    fn datagram(&self, fd: i32) -> Result<bool, Stop> {
        let facts = self.files.socket_facts(fd).map_err(refused)?;
        Ok(facts.kind == sake_files::SocketKind::Datagram)
    }

    /// `at` から `size` バイトの `sockaddr_in` の指す先。
    fn address(&mut self, at: u64, size: u64) -> Result<Endpoint, Stop> {
        if size != sake_mem::guest::len64(socket::SOCKADDR) {
            return Err(UNKNOWN);
        }
        let bytes = self.take(at, socket::SOCKADDR)?;
        let Peer { address, port } = socket::peer(&bytes).ok_or(UNKNOWN)?;
        Ok(Endpoint { address, port })
    }

    /// `sockaddr_in` と長さを返す (番地が 0 なら何もしない)。
    fn give_address(&mut self, (at, size_at): (u64, u64), endpoint: Endpoint) -> Result<(), Stop> {
        if at == 0 {
            return Ok(());
        }
        let room = self.word32(size_at)?;
        let bytes = socket::sockaddr(Peer { address: endpoint.address, port: endpoint.port });
        let shown = usize::try_from(room).ok().and_then(|room| bytes.get(..room.min(bytes.len()))).ok_or(UNKNOWN)?;
        self.give(at, shown)?;
        self.give(size_at, &16u32.to_le_bytes())?;
        Ok(())
    }

    /// `at` の 32 ビットの値。
    fn word32(&mut self, at: u64) -> Result<u32, Stop> {
        let bytes = self.take(at, 4)?;
        let word: [u8; 4] = bytes.as_slice().try_into().map_err(|_| Stop::Unmeasured(Case::Address))?;
        Ok(u32::from_le_bytes(word))
    }

    fn connect(&mut self, fd: i32, at: u64, size: u64) -> Answer {
        let datagram = self.datagram(fd)?;
        let to = self.address(at, size)?;
        if datagram {
            self.files.datagram_connect(fd, Some(to)).map_err(refused)?;
        } else {
            let dontwait = self.dontwait(fd, 0)?;
            // (つなぎを始めた呼び出しの後で、相手が外かが決まる)
            match self.files.internet_connect(fd, to) {
                Ok(()) => {}
                Err(failure) => return Err(waiting(failure, dontwait, self.waker(fd)?)),
            }
        }
        Ok(DONE)
    }

    fn accept(&mut self, fd: i32, at: u64, size_at: u64) -> Answer {
        let dontwait = self.dontwait(fd, 0)?;
        let made = self.files.internet_accept(fd, Status::default(), false).map_err(|failure| waiting(failure, dontwait, Waker::Nobody))?;
        let from = self.files.internet_peer(made).map_err(refused)?;
        self.give_address((at, size_at), from)?;
        Ok(signed(made.into()))
    }

    fn own_name(&mut self, fd: i32, at: u64, size_at: u64) -> Answer {
        self.files.socket_facts(fd).map_err(refused)?;
        let own = self.files.internet_endpoint(fd).ok_or(UNKNOWN)?;
        self.give_address((at, size_at), own)?;
        Ok(DONE)
    }

    fn peer_name(&mut self, fd: i32, at: u64, size_at: u64) -> Answer {
        let peer = self.files.internet_peer(fd).map_err(refused)?;
        self.give_address((at, size_at), peer)?;
        Ok(DONE)
    }

    /// send(2)・sendto(2)。
    pub(super) fn send(&mut self, fd: i32, buffers: &Buffers, flags: u64, (to, to_size): (u64, u64)) -> Answer {
        let count = buffers.total();
        flags_known(flags)?;
        let datagram = self.datagram(fd)?;
        let dontwait = self.dontwait(fd, flags)?;
        length(count)?;
        let data = self.gather(buffers)?;
        // (一部に触れられない番地からの送りは、確かめていない)
        if sake_mem::guest::len64(data.len()) < count {
            return Err(Stop::Unmeasured(Case::Address));
        }
        if datagram {
            let to = if to == 0 { None } else { Some(self.address(to, to_size)?) };
            self.files.datagram_send(fd, to, &data).map_err(|failure| waiting(failure, dontwait, Waker::Nobody))?;
            return Ok((count, 0));
        }
        // (流れのソケットに相手を指す形は確かめていない)
        if to != 0 {
            return Err(UNKNOWN);
        }
        let waker = self.waker(fd)?;
        let before = self.pending.sent;
        let rest = data.get(before..).ok_or(UNKNOWN)?;
        let sent = match self.files.internet_send(fd, rest) {
            // (一部が入った後の失敗の答え方は、確かめていない)
            Err(sake_files::Failure::Refused(refusal)) if before != 0 && refusal != Refusal::WouldBlock => return Err(UNKNOWN),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => return Err(self.broken_pipe()),
            other => other.map_err(|failure| waiting(failure, dontwait, waker))?,
        };
        let total = before.saturating_add(sent);
        // (待つ送りは、全部が入るまで戻らない。外の相手は読み進めるが、ループバックには読む者がいない)
        if total < data.len() && !dontwait {
            if waker != Waker::Outside {
                return Err(UNKNOWN);
            }
            self.pending.sent = total;
            return Err(Stop::Wait);
        }
        self.pending.sent = 0;
        Ok((sake_mem::guest::len64(total), 0))
    }

    /// recv(2)・recvfrom(2)。
    pub(super) fn receive(&mut self, fd: i32, buffers: &Buffers, flags: u64, (from, from_size): (u64, u64)) -> Answer {
        let count = buffers.total();
        flags_known(flags)?;
        let datagram = self.datagram(fd)?;
        let dontwait = self.dontwait(fd, flags)?;
        let mut data = Vec::new();
        room(&mut data, length(count.min(MOST))?)?;
        let got = if datagram {
            let how = Reception { keep: false, dontwait };
            let arrival = self.files.datagram_receive(fd, &mut data, how).map_err(|failure| waiting(failure, dontwait, Waker::Nobody))?;
            if let Some(sender) = arrival.from {
                self.give_address((from, from_size), sender)?;
            }
            arrival.copied
        } else {
            // (流れのソケットの送り手を聞く形は確かめていない)
            if from != 0 {
                return Err(UNKNOWN);
            }
            let waker = self.waker(fd)?;
            self.files.internet_receive(fd, &mut data, false).map_err(|failure| waiting(failure, dontwait, waker))?
        };
        let data = data.get(..got).ok_or(UNKNOWN)?;
        self.give_all(buffers, data)
    }

    fn set_option(&mut self, fd: i32, (level, name): (u64, u64), at: u64, size: u64) -> Answer {
        self.files.socket_facts(fd).map_err(refused)?;
        match socket::setting(Asked { level, name }) {
            Some(Setting::Reuse) if size == 4 => {
                let value = self.word32(at)?;
                self.files.set_reuse(fd, value != 0).map_err(refused)?;
                Ok(DONE)
            }
            Some(Setting::Reuse | Setting::Error | Setting::Kind) | None => Err(UNKNOWN),
        }
    }

    fn get_option(&mut self, fd: i32, (level, name): (u64, u64), at: u64, size_at: u64) -> Answer {
        let facts = self.files.socket_facts(fd).map_err(refused)?;
        let value: u32 = match socket::setting(Asked { level, name }) {
            Some(Setting::Kind) => {
                if facts.kind == sake_files::SocketKind::Datagram { 2 } else { 1 }
            }
            Some(Setting::Error) => match self.files.socket_fault(fd).map_err(refused)? {
                Some(refusal) => match Stop::from(refusal) {
                    Stop::Errno(error) => error.into(),
                    Stop::Wait | Stop::Blocked | Stop::Sleeping(_) | Stop::Unmeasured(_) | Stop::End(_) => return Err(UNKNOWN),
                },
                None => 0,
            },
            Some(Setting::Reuse) | None => return Err(UNKNOWN),
        };
        // (入れ物が 4 バイトより短い形は確かめていない)
        if self.word32(size_at)? < 4 {
            return Err(UNKNOWN);
        }
        self.give(at, &value.to_le_bytes())?;
        self.give(size_at, &4u32.to_le_bytes())?;
        Ok(DONE)
    }

    fn shut(&mut self, fd: i32, how: i32) -> Answer {
        let datagram = self.datagram(fd)?;
        let closed = socket::shutdown(how).ok_or(Stop::Errno(22))?;
        let shut = Shut { read: closed.read, write: closed.write };
        let done = if datagram { self.files.datagram_shutdown(fd, shut) } else { self.files.internet_shutdown(fd, shut) };
        done.map_err(refused)?;
        Ok(DONE)
    }
}
