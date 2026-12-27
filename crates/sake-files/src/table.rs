//! 開いたファイルとパイプと記述子の表。
//!
//! 位置・向き・状態の旗は、開いたもの (open file description) が持ち、`dup` した記述子が分け合う。`exec` で閉じるかだけを
//! 記述子が持つ。

use sake_net_core::inet::attempts::{Attempt, Attempts, Unreached};
use sake_net_core::inet::datagrams::{Datagram, Datagrams};
use crate::counter::Counter;
use crate::interest::{Interests, Side, Source};
use crate::route::RouteKind;
use sake_net_core::inet::streams::{Arrived, Parting, Phase, Streams};
use sake_net_core::inet::{ANY, Claim as PortClaim, Endpoint, InternetRow, InternetState, Lingering, Ports, Transport};
use sake_net_core::local::{Arrival, Ends, Listeners, Mail, Pairs, Peering, Ready, Shut, SocketLink};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::descriptors::Unnamed;
use crate::tree::Held;
use crate::pipe::{Pipe, Room};
use crate::times::{Time, Times, Touch};
use crate::shown::{Shown, SocketKind, SocketRow, pipe_number};
use crate::tree::NodeId;
use crate::{Answer, Case, Failure, Manner, Refusal, Rules};

/// 開いた向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読むだけ。
    Read,
    /// 書くだけ。
    Write,
    /// 読み書き。
    ReadWrite,
}

impl Access {
    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読めれば真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn reads(self) -> bool {
        matches!(self, Access::Read | Access::ReadWrite)
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書ければ真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Access::Write | Access::ReadWrite)
    }
}

/// 開いた後でも変えられる状態の旗の集まり。ビットは OS の番号ではない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status(u8);

impl Status {
    /// 旗が無い。
    pub const NONE: Status = Status(0);
    /// 待たない (`O_NONBLOCK`)。
    pub const NONBLOCK: Status = Status(1);
    /// 終わりへ書く (`O_APPEND`)。
    pub const APPEND: Status = Status(2);
    /// 用意ができれば知らせる (`O_ASYNC`)。
    pub const ASYNC: Status = Status(4);
    /// 書けば記憶まで届ける (`O_SYNC`)。
    pub const SYNC: Status = Status(8);
    /// 内容だけを記憶まで届ける (`O_DSYNC`)。
    pub const DATA_SYNC: Status = Status(16);

    /// 読んだ時刻を残さない (`O_NOATIME`)。
    pub const QUIET: Status = Status(32);

    /// OS の旗 `flags` のうち、対応 `table` にあるものの集まり。
    ///
    /// # 契約
    /// - 後: `flags` に立っている旗の全て @test(files_match_linux)
    #[must_use]
    pub fn from_bits(flags: u32, table: &[(u32, Status)]) -> Status {
        let mut all = Status::NONE;
        for (bit, one) in table {
            if flags & bit != 0 {
                all = all.with(*one);
            }
        }
        all
    }

    /// 両方の旗の集まり。
    ///
    /// # 契約
    /// - 後: どちらかにある旗の全て @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn with(self, other: Status) -> Status {
        Status(self.0 | other.0)
    }

    /// `other` の旗を除いた集まり。
    ///
    /// # 契約
    /// - 後: `other` に無い旗の全て @test(files_match_linux)
    #[must_use]
    pub const fn without(self, other: Status) -> Status {
        Status(self.0 & !other.0)
    }

    /// `other` の旗の全てを持つか。
    ///
    /// # 契約
    /// - 後: 全て持てば真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn has(self, other: Status) -> bool {
        self.0 & other.0 == other.0
    }
}

/// 開いたものの向きと状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// 開いた向き。
    pub access: Access,
    /// 状態の旗。
    pub status: Status,
    /// 書いたか、開くときに切り詰めたか (macOS は `F_GETFL` で見せる)。
    pub written: bool,
    /// OS の層が示すために覚えた旗。
    pub kept: u32,
}


/// ソケットのファイルとしての状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Socket {
    pub(crate) kind: SocketKind,
    /// 権限。
    pub(crate) mode: u16,
    /// 時刻。作った時刻は残らない (Linux の sockfs はどれも 0 で始まる)。
    pub(crate) times: Times,
    /// つながる前に閉じた向き。
    pub(crate) shut: Shut,
    /// 番地の使い回しを頼んだ (`SO_REUSEADDR`)。
    pub(crate) reuse: bool,
    /// 相手が居るかの確かめを頼んだ (`SO_KEEPALIVE`)。ループバックの相手は消えずに居なくならないので、観察できるのはこの値だけ。
    pub(crate) keepalive: bool,
    /// 届かなかった知らせを、相手を決めていなくても受ける (`IP_RECVERR`)。
    pub(crate) reports: bool,
}

impl Socket {
    /// 作ったばかりの `kind` のソケット。
    fn new(kind: SocketKind) -> Socket {
        Socket { kind, mode: SOCKET_MODE, times: Times::new(Time::default()), shut: Shut::default(), reuse: false, keepalive: false, reports: false }
    }
}

/// 問い合わせのソケット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    socket: Socket,
    /// 番号 (決まっていなければ 0)。
    port: u32,
    pub(crate) kind: RouteKind,
}

/// ソケットの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bound {
    /// `sockaddr_un` の種類より後ろ。
    pub(crate) path: Vec<u8>,
    /// 名前の引き方。
    pub(crate) claim: Claim,
}

/// 名前の引き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// ファイルの名前で、この節。
    Node(NodeId),
    /// ファイルの無い名前。
    Abstract,
    /// 待ち受けるソケットの名前を引き継いだ、受け付けの側。名前で引けない。
    Inherited,
}

impl Bound {
    /// ファイルの名前なら、その節。
    pub(crate) const fn node(&self) -> Option<NodeId> {
        match self.claim {
            Claim::Node(node) => Some(node),
            Claim::Abstract | Claim::Inherited => None,
        }
    }
}

/// つながった端の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Linked {
    pub(crate) local: Endpoint,
    pub(crate) remote: Endpoint,
}

/// 選ぶ名前の番号の数 (16 進の 5 桁)。
const ANY_NAMES: u32 = 0x10_0000;

/// 作ったソケットの権限。
const SOCKET_MODE: u16 = 0o777;

/// 開いたものの指す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// 木の中のもの。
    Node(NodeId),
    /// パイプの読む側。
    PipeRead(u64),
    /// パイプの書く側。
    PipeWrite(u64),
    /// 端末などの外の口。番号は OS の層が付ける。
    Outside(u32),
    /// 相手の無いソケット。
    Socket(u64),
    /// `AF_INET` の流れのソケット。
    Inet(u64),
    /// OS への問い合わせのソケット。
    Route(u64),
    /// 数を数える口。
    Counter(u64),
    /// epoll。
    Watcher(u64),
    /// 開いた名前つきパイプ。向きは開き方が持つ。
    Fifo {
        /// 名前の指すもの。
        node: NodeId,
        /// 内容を持つパイプ。
        pipe: u64,
        /// 開いたときに相手が居なければ、それまでに相手が開いた回数。居れば `u64::MAX`。
        quiet: u64,
    },
}

/// 開いたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Description {
    pub(crate) target: Target,
    /// 次に読み書きする位置。負にならない。
    pub(crate) offset: i64,
    pub(crate) opened: Opened,
    /// 分け合う記述子の数。
    holders: usize,
}

/// 記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Descriptor {
    description: u64,
    close_on_exec: bool,
}

/// 記述子の表の、始めの大きさ。
const FIRST_SIZE: u32 = 64;
/// 表を広げる単位 (1 KiB に入るファイルの指し先の数)。
const SIZE_UNIT: u32 = 128;

/// 番号 `fd` の入る、広げた表の大きさ (Linux の `alloc_fdtable`)。
const fn grown(fd: u32) -> u32 {
    (fd / SIZE_UNIT).saturating_add(1).next_power_of_two().saturating_mul(SIZE_UNIT)
}

/// 一つのプロセスの記述子の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Descriptors(BTreeMap<i32, Descriptor>, u32);

impl Descriptors {
    /// 記述子の数。
    pub(crate) fn count(&self) -> usize {
        self.0.len()
    }

    /// 表の大きさ (Linux の `max_fds`)。大きくなるだけで、縮まない。
    pub(crate) const fn size(&self) -> u32 {
        if self.1 < FIRST_SIZE { FIRST_SIZE } else { self.1 }
    }

    /// 番号 `fd` の入る大きさにする。
    fn hold(&mut self, fd: i32) {
        if let Ok(fd) = u32::try_from(fd)
            && fd >= self.size()
        {
            self.1 = grown(fd);
        }
    }
}

/// 開いたものの全ての表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Table {
    descriptions: BTreeMap<u64, Description>,
    /// 開いたものの持つ、内容の写し。
    kept: BTreeMap<u64, Vec<u8>>,
    /// 今のプロセスの記述子。
    descriptors: Descriptors,
    pipes: BTreeMap<u64, Pipe>,
    sockets: BTreeMap<u64, Socket>,
    /// `AF_INET` のソケット (`/proc/net/unix` には並ばない)。
    internet: BTreeMap<u64, Socket>,
    ports: Ports,
    /// つながった `AF_INET` の流れ。
    streams: Streams,
    /// `AF_INET` の伝文の受け口。
    datagrams: Datagrams,
    /// `AF_INET` のソケットを作った利用者。
    owners: BTreeMap<u64, u32>,
    /// 待たない接続の、まだ知らせていない成り行き。
    attempts: Attempts,
    /// つながった端の、自分と相手の番地。
    linked: BTreeMap<u64, Linked>,
    pairs: Pairs,
    mail: Mail,
    /// 記述子でなくホストが持つソケット。
    hosted: Vec<u64>,
    /// 外へのつなぎをホストが引き受けるか。
    /// 問い合わせのソケット。
    routes: BTreeMap<u64, Route>,
    counters: BTreeMap<u64, Counter>,
    /// epoll の見張る物。
    watchers: BTreeMap<u64, Interests>,
    networked: Option<[u8; 4]>,
    /// ホストが持つ、外の相手の側の流れの端。
    remote: Vec<u64>,
    /// 名前の付いたソケット。
    bound: BTreeMap<u64, Bound>,
    /// 名前の節のうち、放すもの。
    released: Vec<NodeId>,
    /// 次に選ぶ、名前の無い名前の番号。
    names: u32,
    listeners: Listeners,
    /// 開いている名前つきパイプの、内容を持つパイプ。
    fifos: BTreeMap<NodeId, u64>,
    next: u64,
    limit: i32,
    /// 記述子の指すものが変わった回数。
    changes: u64,
}

/// パイプに内容が入ったときの起こしの旗 (`EPOLLIN | EPOLLRDNORM`)。
const READABLE_NOW: u32 = 0x41;
/// パイプが空いたときの起こしの旗 (`EPOLLOUT | EPOLLWRNORM`)。
const WRITTEN_OUT: u32 = 0x104;

/// 記述子が指していない番号。
const BAD: Failure = Failure::Refused(Refusal::BadDescriptor);

impl Table {
    /// 開いたものの無い表。
    pub(crate) const fn new(limit: i32) -> Table {
        Table { descriptions: BTreeMap::new(), kept: BTreeMap::new(), descriptors: Descriptors(BTreeMap::new(), 0), pipes: BTreeMap::new(), sockets: BTreeMap::new(), internet: BTreeMap::new(), ports: Ports::new(), streams: Streams::new(), datagrams: Datagrams::new(), owners: BTreeMap::new(), attempts: Attempts::new(), linked: BTreeMap::new(), pairs: Pairs::new(), mail: Mail::new(), hosted: Vec::new(), routes: BTreeMap::new(), counters: BTreeMap::new(), watchers: BTreeMap::new(), networked: None, remote: Vec::new(), bound: BTreeMap::new(), released: Vec::new(), names: 0, listeners: Listeners::new(), fifos: BTreeMap::new(), next: 0, limit, changes: 0 }
    }

    /// 記述子の番号の上限か (その番号は使えない)。
    pub(crate) const fn is_number(&self, fd: i32) -> bool {
        0 <= fd && fd < self.limit
    }

    /// `from` 以上の、空いている最も小さい番号。
    pub(crate) fn lowest(&self, from: i32) -> Answer<i32> {
        (from.max(0)..self.limit).find(|fd| !self.descriptors.0.contains_key(fd)).ok_or(Failure::Refused(Refusal::TooManyOpen))
    }

    /// 使っていない番号 (開いたものかパイプ)。
    #[flux_rs::spec(fn(&mut Self) -> Result<u64, Failure>)]
    fn fresh(&mut self) -> Answer<u64> {
        let id = self.next;
        self.next = id.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        Ok(id)
    }

    /// 空いている記述子に、`kind` の相手の無いソケットを開く。
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<i32, Failure>)]
    pub(crate) fn socket(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Socket(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.sockets.insert(id, Socket::new(kind));
        if kind == SocketKind::Datagram {
            self.mail.open(id);
        }
        Ok(fd)
    }

    /// 空いている記述子に、数を数える口を開く。
    #[flux_rs::spec(fn(&mut Self, Counter, Status, bool) -> Result<i32, Failure>)]
    pub(crate) fn counter(&mut self, counter: Counter, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Counter(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.counters.insert(id, counter);
        Ok(fd)
    }

    /// 空いている記述子に、何も見張らない epoll を開く。
    pub(crate) fn watcher(&mut self, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Watcher(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.watchers.insert(id, Interests::default());
        Ok(fd)
    }

    pub(crate) fn interests(&self, id: u64) -> Answer<&Interests> {
        self.watchers.get(&id).ok_or(Failure::Broken("epoll が無い"))
    }

    pub(crate) fn interests_mut(&mut self, id: u64) -> Answer<&mut Interests> {
        self.watchers.get_mut(&id).ok_or(Failure::Broken("epoll が無い"))
    }

    /// 記述子 `fd` の指す開いたものの番号。
    pub(crate) fn number_of(&self, fd: i32) -> Answer<u64> {
        Ok(self.descriptors.0.get(&fd).ok_or(BAD)?.description)
    }

    /// 番号 `id` の開いたもの。
    pub(crate) fn held_open(&self, id: u64) -> Answer<&Description> {
        self.descriptions.get(&id).ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// 番号 `object` のパイプか数える口の、`side` の側を `bits` で起こす。
    pub(crate) fn wake(&mut self, object: u64, side: Side, bits: u32) {
        for interests in self.watchers.values_mut() {
            interests.wake(Source { object, side }, bits);
        }
    }

    pub(crate) fn counter_mut(&mut self, id: u64) -> Answer<&mut Counter> {
        self.counters.get_mut(&id).ok_or(Failure::Broken("数を数える口が無い"))
    }

    pub(crate) fn counter_state(&self, id: u64) -> Answer<Counter> {
        self.counters.get(&id).copied().ok_or(Failure::Broken("数を数える口が無い"))
    }

    /// 空いている記述子に、`AF_INET` の流れのソケットを開く。
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<i32, Failure>)]
    pub(crate) fn internet_socket(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Inet(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.internet.insert(id, Socket::new(kind));
        if kind == SocketKind::Datagram {
            self.datagrams.open(id);
        }
        Ok(fd)
    }

    /// `AF_INET` のソケット `id` の番地と port を放す。
    fn forget(&mut self, id: u64) {
        self.internet.remove(&id);
        self.ports.release(id);
        self.linked.remove(&id);
        self.attempts.forget(id);
        self.datagrams.close(id);
        self.owners.remove(&id);
    }

    /// ソケット `id` の番地 (つながっていなければ持つ port、それも無ければ 0.0.0.0:0)。
    pub(crate) fn internet_local(&self, id: u64) -> Endpoint {
        match self.linked.get(&id) {
            Some(linked) => linked.local,
            // (結果をまだ受け取っていない接続は、送り元を 127.0.0.1 に決めている)
            // (外への接続の送り元は、ホストがつないで決まる)
            None if self.attempts.of(id).is_some_and(|attempt| !matches!(attempt, Attempt::Dialing { .. })) => Endpoint { address: [127, 0, 0, 1], port: self.ports.endpoint(id).port },
            None => {
                let held = self.ports.endpoint(id);
                // (相手を決めた伝文のソケットは、番地をその相手への送り元に決める)
                match self.datagrams.peer(id) {
                    Some(Endpoint { address: [127, ..], .. }) if held.address == ANY => Endpoint { address: [127, 0, 0, 1], ..held },
                    Some(_) if held.address == ANY => Endpoint { address: self.networked.absent(Absent::Unset, ANY), ..held },
                    Some(_) | None => held,
                }
            }
        }
    }

    /// 相手の終わりが `id` に届いた。先に終えていた側は、開いたままでも `TIME_WAIT` に移る。
    pub(crate) fn finish_arrived(&mut self, id: u64) {
        self.ports.linger_again(id);
        if self.streams.waited_out(id)
            && let Some(remote) = self.internet_remote(id)
        {
            let local = self.internet_local(id);
            self.ports.linger(id, local, remote, true);
        }
    }

    /// つながった相手の番地。
    pub(crate) fn internet_remote(&self, id: u64) -> Option<Endpoint> {
        self.linked.get(&id).map(|linked| linked.remote)
    }

    pub(crate) const fn streams(&self) -> &Streams {
        &self.streams
    }

    pub(crate) const fn streams_mut(&mut self) -> &mut Streams {
        &mut self.streams
    }

    /// 記述子 `fd` のソケット。
    fn socket_of(&self, fd: i32) -> Answer<&Socket> {
        let socket = match self.description(fd)?.target {
            Target::Inet(id) => self.internet.get(&id),
            Target::Route(id) => self.routes.get(&id).map(|route| &route.socket),
            Target::Socket(id) => self.sockets.get(&id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) => return Err(Refusal::NotSocket.into()),
        };
        socket.ok_or(Failure::Broken("ソケットが無い"))
    }

    /// 記述子 `fd` のソケットを変える。
    fn socket_of_mut(&mut self, fd: i32) -> Answer<&mut Socket> {
        let socket = match self.description(fd)?.target {
            Target::Inet(id) => self.internet.get_mut(&id),
            Target::Route(id) => self.routes.get_mut(&id).map(|route| &mut route.socket),
            Target::Socket(id) => self.sockets.get_mut(&id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) => return Err(Refusal::NotSocket.into()),
        };
        socket.ok_or(Failure::Broken("ソケットが無い"))
    }

    /// ソケット `fd` が番地の使い回しを頼んでいるか。
    pub(crate) fn reuse(&self, fd: i32) -> Answer<bool> {
        self.socket_of(fd).map(|socket| socket.reuse)
    }

    /// ソケット `fd` が相手の確かめを頼んでいるか。
    pub(crate) fn keepalive(&self, fd: i32) -> Answer<bool> {
        self.socket_of(fd).map(|socket| socket.keepalive)
    }

    /// 相手の確かめの頼みを変える。
    pub(crate) fn set_keepalive(&mut self, fd: i32, keepalive: bool) -> Answer<()> {
        self.socket_of_mut(fd)?.keepalive = keepalive;
        self.touch();
        Ok(())
    }

    /// 届かなかった知らせを、いつも受けるソケットか。
    pub(crate) fn reports(&self, id: u64) -> bool {
        self.internet.get(&id).is_some_and(|socket| socket.reports)
    }

    /// 届かなかった知らせの受け方を変える。`AF_UNIX` のソケットは持たない。
    pub(crate) fn set_reports(&mut self, fd: i32, reports: bool) -> Answer<()> {
        match self.description(fd)?.target {
            Target::Inet(id) => self.internet.get_mut(&id).ok_or(Failure::Broken("ソケットが無い"))?.reports = reports,
            Target::Socket(_) | Target::Route(_) => return Err(Refusal::NotSupported.into()),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) => return Err(Refusal::NotSocket.into()),
        }
        self.touch();
        Ok(())
    }

    pub(crate) fn route_socket(&mut self, kind: RouteKind, status: Status, close_on_exec: bool) -> Answer<i32> {
        let fd = self.lowest(0)?;
        let id = self.fresh()?;
        self.open(fd, Target::Route(id), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.routes.insert(id, Route { socket: Socket::new(SocketKind::Datagram), port: 0, kind });
        self.datagrams.open(id);
        Ok(fd)
    }

    pub(crate) fn route(&self, id: u64) -> Answer<Route> {
        self.routes.get(&id).copied().ok_or(Failure::Broken("ソケットが無い"))
    }

    pub(crate) fn route_port(&self, id: u64) -> u32 {
        self.routes.get(&id).map(|route| route.port).absent(Absent::NotFound, 0)
    }

    pub(crate) fn route_bind(&mut self, id: u64, wanted: u32, process: u32) -> Answer<()> {
        let held = self.route_port(id);
        if held != 0 {
            return if wanted == 0 || wanted == held { Ok(()) } else { Err(Refusal::Invalid.into()) };
        }
        let taken = |port: u32| self.routes.values().any(|route| route.port == port);
        let port = if wanted != 0 {
            if taken(wanted) {
                return Err(Refusal::AddressInUse.into());
            }
            wanted
        } else if taken(process) {
            // (Linux は -4096 から下へ探す)
            let mut port = 4096u32.wrapping_neg();
            while taken(port) {
                port = port.wrapping_sub(1);
            }
            port
        } else {
            process
        };
        self.routes.get_mut(&id).ok_or(Failure::Broken("ソケットが無い"))?.port = port;
        self.touch();
        Ok(())
    }

    /// 番地の使い回しの頼みを変える。
    pub(crate) fn set_reuse(&mut self, fd: i32, reuse: bool) -> Answer<()> {
        if let Target::Inet(id) = self.description(fd)?.target {
            self.ports.share(id, reuse);
        }
        self.socket_of_mut(fd)?.reuse = reuse;
        self.touch();
        Ok(())
    }

    /// 記述子 `fd` の `AF_INET` のソケットを作った利用者を覚える。
    pub(crate) fn own_internet(&mut self, fd: i32, user: u32) -> Answer<()> {
        if let Target::Inet(id) = self.description(fd)?.target {
            self.owners.insert(id, user);
        }
        Ok(())
    }

    /// `AF_INET` の表に並ぶ行。待ち受け、接続の順で、閉じた後に残るものは最後。
    pub(crate) fn internet_rows(&self, transport: Transport) -> Vec<InternetRow> {
        let mut listening = Vec::new();
        let mut rows = Vec::new();
        for (&id, socket) in &self.internet {
            let user = self.owners.get(&id).copied().absent(Absent::NotFound, 0);
            // (受け付けを待つ側には、まだ inode が無い)
            let inode = if self.listeners.waiting(id) { 0 } else { pipe_number(id) };
            let local = self.internet_local(id);
            let row = InternetRow { local, remote: Endpoint::default(), state: InternetState::Listening, received: 0, user, inode, dropped: 0, remaining: 0 };
            match (transport, socket.kind) {
                (Transport::Datagram, SocketKind::Datagram) if local.port != 0 => {
                    let peer = self.datagrams.peer(id);
                    let (held, dropped) = self.datagrams.usage(id);
                    let state = if peer.is_some() { InternetState::Established } else { InternetState::Closed };
                    rows.push(InternetRow { remote: peer.absent(Absent::Unset, Endpoint::default()), state, received: held, dropped, ..row });
                }
                (Transport::Stream, SocketKind::Stream) if self.listeners.listening(id) => listening.push(InternetRow { received: self.listeners.queued(id), ..row }),
                (Transport::Stream, SocketKind::Stream) => {
                    if let Some((phase, received)) = self.streams.listed(id)
                        && let Some(remote) = self.internet_remote(id)
                    {
                        let state = match phase {
                            Phase::Established => InternetState::Established,
                            Phase::FinWait2 => InternetState::FinWait2,
                            Phase::CloseWait => InternetState::CloseWait,
                        };
                        rows.push(InternetRow { remote, state, received, ..row });
                    } else if let Some(Attempt::Waiting { to, .. } | Attempt::Dialing { to, .. }) = self.attempts.of(id) {
                        rows.push(InternetRow { remote: to, state: InternetState::SynSent, ..row });
                    }
                }
                (Transport::Datagram | Transport::Stream, SocketKind::Datagram | SocketKind::Stream | SocketKind::Packet) => {}
            }
        }
        listening.append(&mut rows);
        if transport == Transport::Stream {
            for Lingering { local, remote, both, seconds } in self.ports.lingering() {
                let state = if both { InternetState::TimeWait } else { InternetState::FinWait2 };
                listening.push(InternetRow { local, remote, state, received: 0, user: 0, inode: 0, dropped: 0, remaining: seconds });
            }
        }
        listening
    }

    pub(crate) const fn datagrams(&self) -> &Datagrams {
        &self.datagrams
    }

    pub(crate) const fn datagrams_mut(&mut self) -> &mut Datagrams {
        &mut self.datagrams
    }

    /// `AF_INET` のソケット `id` の種類。
    pub(crate) fn internet_kind(&self, id: u64) -> Answer<SocketKind> {
        self.internet.get(&id).map(|socket| socket.kind).ok_or(Failure::Broken("ソケットが無い"))
    }

    pub(crate) const fn attempts(&self) -> &Attempts {
        &self.attempts
    }

    pub(crate) const fn attempts_mut(&mut self) -> &mut Attempts {
        &mut self.attempts
    }

    /// 待ち受け `server` の列の空きを待つ接続があれば、空いた分をつなぐ。
    fn admit(&mut self, server: u64) -> Answer<()> {
        if let Some((client, to)) = self.attempts.waiting_for(server)
            && self.internet_queue(client, server, to)?
        {
            self.attempts.set(client, Attempt::Connected);
        }
        Ok(())
    }

    /// ソケットの、まだ知らせていない失敗 (`SO_ERROR`)。知らせたことにする。
    pub(crate) fn fault(&mut self, fd: i32) -> Answer<Option<Refusal>> {
        match self.description(fd)?.target {
            Target::Inet(id) if let Some(why) = self.attempts.tell(id) => Ok(Some(crate::internet::unreached(why))),
            Target::Inet(id) if let Some(why) = self.datagrams.fault(id) => Ok(Some(crate::internet::unreached(why))),
            Target::Inet(id) => Ok(self.streams.fault(id).map(|trouble| if trouble == sake_net_core::local::Trouble::NoReader { Refusal::NoReader } else { Refusal::ConnectionReset })),
            Target::Socket(id) => Ok(self.pairs.fault(id).then_some(Refusal::ConnectionReset)),
            Target::Route(_) => Ok(None),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) => Err(Refusal::NotSocket.into()),
        }
    }

    pub(crate) const fn listeners(&self) -> &Listeners {
        &self.listeners
    }

    /// `client` を `to` に待ち受ける `server` の列につなぐ。列が一杯なら `false`。
    pub(crate) fn internet_queue(&mut self, client: u64, server: u64, to: Endpoint) -> Answer<bool> {
        if self.listeners.full(server)? {
            return Ok(false);
        }
        let end = self.fresh()?;
        // (受けた側は、待ち受ける側の設定を引き継ぐ)
        let (reuse, keepalive) = self.internet.get(&server).map(|socket| (socket.reuse, socket.keepalive)).absent(Absent::NotFound, (false, false));
        self.internet.insert(end, Socket { reuse, keepalive, ..Socket::new(SocketKind::Stream) });
        // (ループバックへの接続の送り元は 127.0.0.1)
        let local = Endpoint { address: [127, 0, 0, 1], port: self.ports.endpoint(client).port };
        self.linked.insert(client, Linked { local, remote: to });
        self.linked.insert(end, Linked { local: to, remote: local });
        if let Some(&owner) = self.owners.get(&server) {
            self.owners.insert(end, owner);
        }
        self.ports.adopt(end, PortClaim { transport: Transport::Stream, wanted: to, reuse });
        self.streams.join(Ends { first: client, second: end });
        self.listeners.push(Arrival { server, end })?;
        self.touch();
        Ok(true)
    }

    /// 待っている `AF_INET` の接続を一つ取り出して、空いている記述子に開く。無ければ `None`。
    pub(crate) fn internet_accept(&mut self, server: u64, status: Status, close_on_exec: bool) -> Answer<Option<i32>> {
        let fd = self.lowest(0)?;
        let Some(end) = self.listeners.pop(server)? else { return Ok(None) };
        self.open(fd, Target::Inet(end), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        self.admit(server)?;
        Ok(Some(fd))
    }

    pub(crate) const fn ports(&self) -> &Ports {
        &self.ports
    }

    pub(crate) const fn ports_mut(&mut self) -> &mut Ports {
        &mut self.ports
    }

    /// ホストが持つ、相手の無いソケットを置く。
    pub(crate) fn hosted_socket(&mut self, kind: SocketKind) -> Answer<u64> {
        let id = self.fresh()?;
        self.sockets.insert(id, Socket::new(kind));
        self.hosted.push(id);
        Ok(id)
    }

    /// ホストの持つ `id` を放す。持っていなければ偽。
    pub(crate) fn hosted_leave(&mut self, id: u64) -> bool {
        if !self.hosted.contains(&id) {
            return false;
        }
        self.hosted.retain(|held| *held != id);
        self.leave(Target::Socket(id));
        self.touch();
        true
    }

    /// 外へのつなぎをホストが引き受ける。
    pub(crate) const fn open_network(&mut self, source: [u8; 4]) {
        self.networked = Some(source);
    }

    pub(crate) const fn network_source(&self) -> Option<[u8; 4]> {
        self.networked
    }

    pub(crate) const fn networked(&self) -> bool {
        self.networked.is_some()
    }

    /// 外からの伝文を積む。
    pub(crate) fn datagram_arrived(&mut self, id: u64, datagram: Datagram) {
        self.datagrams.arrive(id, datagram);
        self.touch();
    }

    /// 外への伝文が届かなかったことを残す。
    pub(crate) fn datagram_bounced(&mut self, id: u64, why: Unreached) {
        self.datagrams.bounce(id, why);
        self.touch();
    }

    /// ホストの返事か相手の内容で進みうる、外との接続があるか。
    pub(crate) fn networking(&self) -> bool {
        !self.remote.is_empty() || self.attempts.dialing() || self.datagrams.awaiting()
    }

    /// 返事を待っている `client` を、外の相手の端につなぐ。待っていなければ `None`。
    pub(crate) fn remote_join(&mut self, client: u64, local: Endpoint) -> Answer<Option<u64>> {
        let Some(Attempt::Dialing { to, .. }) = self.attempts.of(client) else { return Ok(None) };
        let end = self.fresh()?;
        self.linked.insert(client, Linked { local, remote: to });
        self.streams.join(Ends { first: client, second: end });
        self.attempts.set(client, Attempt::Connected);
        self.remote.push(end);
        self.touch();
        Ok(Some(end))
    }

    /// 返事を待っている `client` に、届かなかったことを残す。
    pub(crate) fn remote_fail(&mut self, client: u64, why: Unreached) {
        if matches!(self.attempts.of(client), Some(Attempt::Dialing { .. })) {
            self.attempts.set(client, Attempt::Failed { why, told: false });
            self.touch();
        }
    }

    /// 外の相手の端 `end` を閉じる。
    pub(crate) fn remote_leave(&mut self, end: u64) {
        self.remote.retain(|held| *held != end);
        if let Some(Parting { told: (peer, arrived), .. }) = self.streams.close(end) {
            match arrived {
                Arrived::End => self.finish_arrived(peer),
                Arrived::Reset => self.ports.forget_remnant(peer),
            }
        }
        self.touch();
    }

    /// 外の相手の端 `end` が切断した。
    pub(crate) fn remote_abort(&mut self, end: u64) {
        self.remote.retain(|held| *held != end);
        self.streams.abort(end);
        self.touch();
    }

    /// ホストの持つソケットがあるか。
    pub(crate) const fn hosting(&self) -> bool {
        !self.hosted.is_empty()
    }

    /// ホストの待ち受けの列から一つ取り出す。
    pub(crate) fn host_accept(&mut self, server: u64) -> Answer<Option<u64>> {
        let Some(end) = self.listeners.pop(server)? else { return Ok(None) };
        self.hosted.push(end);
        self.touch();
        Ok(Some(end))
    }

    /// つながった流れか伝文のソケットの組を、空いている二つの記述子に開く。
    #[flux_rs::spec(fn(&mut Self, SocketKind, Status, bool) -> Result<(i32, i32), Failure>)]
    pub(crate) fn socket_pair(&mut self, kind: SocketKind, status: Status, close_on_exec: bool) -> Answer<(i32, i32)> {
        let (first, second) = self.free_pair()?;
        self.socket(kind, status, close_on_exec)?;
        self.socket(kind, status, close_on_exec)?;
        let (Target::Socket(one), Target::Socket(other)) = (self.description(first)?.target, self.description(second)?.target) else {
            return Err(Failure::Broken("作った組がソケットでない"));
        };
        if kind == SocketKind::Datagram {
            self.mail.connect(Peering { from: one, to: other })?;
            self.mail.connect(Peering { from: other, to: one })?;
        } else {
            self.pairs.join(Ends { first: one, second: other }, Shut::default());
        }
        Ok((first, second))
    }

    /// 次に開く二つの記述子の番号。
    pub(crate) fn free_pair(&self) -> Answer<(i32, i32)> {
        let first = self.lowest(0)?;
        Ok((first, self.lowest(first.saturating_add(1))?))
    }

    /// 組のソケットを指す記述子なら、ソケットの番号。
    pub(crate) fn paired(&self, fd: i32) -> Option<u64> {
        match self.description(fd).ok()?.target {
            Target::Socket(id) if self.pairs.holds(id) => Some(id),
            Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) => None,
        }
    }

    /// ソケット `id` の名前。
    pub(crate) fn bound(&self, id: u64) -> Option<&Bound> {
        self.bound.get(&id)
    }

    /// ソケット `id` に名前を付ける。
    pub(crate) fn name(&mut self, id: u64, bound: Bound) {
        self.bound.insert(id, bound);
    }

    /// 節 `node` を名前にするソケット。
    pub(crate) fn at(&self, node: NodeId) -> Option<u64> {
        self.bound.iter().find(|(_, bound)| bound.claim == Claim::Node(node)).map(|(id, _)| *id)
    }

    /// ファイルの無い名前 `path` を持つ、種類 `kind` のソケット。
    pub(crate) fn named(&self, path: &[u8], kind: SocketKind) -> Answer<Option<u64>> {
        for (id, bound) in &self.bound {
            if bound.claim == Claim::Abstract && bound.path == path && self.socket_state(*id)?.kind == kind {
                return Ok(Some(*id));
            }
        }
        Ok(None)
    }

    /// 使っていない、選んだ名前 (始めの 0 と 16 進の 5 桁)。
    #[flux_rs::spec(fn(&mut Self, SocketKind) -> Result<Vec<u8>, Failure>)]
    pub(crate) fn unused_name(&mut self, kind: SocketKind) -> Answer<Vec<u8>> {
        for _ in 0..ANY_NAMES {
            let number = self.names % ANY_NAMES;
            self.names = self.names.wrapping_add(1);
            let mut path = vec![0];
            path.extend_from_slice(format!("{number:05x}").as_bytes());
            if self.named(&path, kind)?.is_none() {
                return Ok(path);
            }
        }
        Err(Failure::Refused(Refusal::NoSpace))
    }

    /// ソケット `id` の相手の名前。つながったことが無ければ `None`。
    pub(crate) fn peer_name(&self, id: u64) -> Option<Vec<u8>> {
        let live = |peer| self.bound.get(&peer).map(|bound| bound.path.clone());
        if !self.mail.holds(id) {
            return self.pairs.peer_name(id, live);
        }
        let peer = self.mail.peer(id)?;
        if self.sockets.contains_key(&peer) { Some(live(peer).absent(Absent::NotFound, Vec::new())) } else { self.mail.gone(id) }
    }

    /// 放す節を取り出す。
    pub(crate) fn take_released(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.released)
    }

    /// 待ち受けているソケットか。
    pub(crate) fn listening(&self, id: u64) -> bool {
        self.listeners.listening(id)
    }

    /// 待ち受けを始めるか、待てる数を変える。
    pub(crate) fn listen(&mut self, id: u64, backlog: u32) {
        self.listeners.listen(id, backlog);
        self.touch();
    }

    /// `client` を、待ち受ける `server` の列につなぐ。列が一杯なら `false`。
    pub(crate) fn queue(&mut self, client: u64, server: u64) -> Answer<bool> {
        let kind = self.socket_state(server)?.kind;
        if self.listeners.full(server)? {
            return Ok(false);
        }
        let end = self.fresh()?;
        self.sockets.insert(end, Socket::new(kind));
        let path = self.bound.get(&server).ok_or(Failure::Broken("待ち受けに名前が無い"))?.path.clone();
        self.bound.insert(end, Bound { path, claim: Claim::Inherited });
        let shut = self.socket_state(client)?.shut;
        self.pairs.join(Ends { first: client, second: end }, shut);
        self.listeners.push(Arrival { server, end })?;
        self.touch();
        Ok(true)
    }

    /// 待っている接続を一つ取り出して、空いている記述子に開く。無ければ `None`。
    pub(crate) fn accept(&mut self, server: u64, status: Status, close_on_exec: bool) -> Answer<Option<i32>> {
        let fd = self.lowest(0)?;
        let Some(end) = self.listeners.pop(server)? else { return Ok(None) };
        self.open(fd, Target::Socket(end), Opened { access: Access::ReadWrite, status, written: false, kept: 0 }, close_on_exec)?;
        Ok(Some(fd))
    }

    /// 受け付けを待つ接続があるか。
    pub(crate) fn has_pending(&self, id: u64) -> bool {
        self.listeners.has_pending(id)
    }

    /// つながった組。
    pub(crate) const fn mail(&self) -> &Mail {
        &self.mail
    }

    pub(crate) const fn mail_mut(&mut self) -> &mut Mail {
        &mut self.mail
    }

    /// `/proc/net/unix` のつながり。
    fn link(&self, id: u64) -> SocketLink {
        match self.mail.referred(id) {
            Some((referrers, established)) => SocketLink::Message { referrers, established },
            None => self.pairs.link(id),
        }
    }

    pub(crate) const fn pairs(&self) -> &Pairs {
        &self.pairs
    }

    /// つながった組を変えるために借りる。
    pub(crate) const fn pairs_mut(&mut self) -> &mut Pairs {
        &mut self.pairs
    }

    /// 開いているソケットの種類と inode 番号とつながり。作った順。
    pub(crate) fn sockets(&self) -> Vec<SocketRow> {
        let mut list = Vec::with_capacity(self.sockets.len());
        for (id, socket) in &self.sockets {
            // (受け付けを待つ側には、まだ inode が無い)
            let inode = if self.listeners.waiting(*id) { 0 } else { pipe_number(*id) };
            list.push(SocketRow { kind: socket.kind, inode, listening: self.listeners.listening(*id), link: self.link(*id), name: self.bound.get(id).map(|bound| bound.path.clone()).absent(Absent::Unset, Vec::new()) });
        }
        list
    }

    /// ソケット `id`。
    pub(crate) fn socket_state(&self, id: u64) -> Answer<Socket> {
        self.sockets.get(&id).or_else(|| self.internet.get(&id)).or_else(|| self.routes.get(&id).map(|route| &route.socket)).copied().ok_or(Failure::Broken("ソケットが無い"))
    }

    /// ソケット `id` を変えるために借りる。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<&mut Socket, Failure>)]
    pub(crate) fn socket_mut(&mut self, id: u64) -> Answer<&mut Socket> {
        self.sockets.get_mut(&id).or_else(|| self.internet.get_mut(&id)).or_else(|| self.routes.get_mut(&id).map(|route| &mut route.socket)).ok_or(Failure::Broken("ソケットが無い"))
    }

    /// ソケット `id` の `stat`。
    pub(crate) fn socket_shown(&self, id: u64) -> Answer<Shown> {
        let socket = self.socket_state(id)?;
        Ok(Shown::Socket { number: id, mode: socket.mode, times: socket.times })
    }

    /// 今のプロセスの記述子の表の大きさ。
    pub(crate) const fn held_size(&self) -> u32 {
        self.descriptors.size()
    }

    /// 空いている記述子 `fd` に `target` を開く。
    #[flux_rs::spec(fn(&mut Self, i32, Target, Opened, bool) -> Result<u64, Failure>)]
    pub(crate) fn open(&mut self, fd: i32, target: Target, opened: Opened, close_on_exec: bool) -> Answer<u64> {
        let description = self.fresh()?;
        self.descriptions.insert(description, Description { target, offset: 0, opened, holders: 1 });
        self.descriptors.hold(fd);
        self.descriptors.0.insert(fd, Descriptor { description, close_on_exec });
        self.changes = self.changes.saturating_add(1);
        Ok(description)
    }

    /// 記述子の指すものが変わった回数。
    pub(crate) const fn changes(&self) -> u64 {
        self.changes
    }

    /// 記述子の無いプロセスが終わったことも、変化に数える。
    pub(crate) const fn touch(&mut self) {
        self.changes = self.changes.saturating_add(1);
    }

    /// 今のプロセスの記述子の数。
    pub(crate) fn count(&self) -> usize {
        self.descriptors.count()
    }

    /// 今のプロセスの記述子の、番号と開いた先と向き。
    pub(crate) fn held(&self) -> Answer<Vec<(i32, Held, Access)>> {
        self.held_by(&self.descriptors)
    }

    /// `descriptors` の番号と開いた先と向き。
    pub(crate) fn held_by(&self, descriptors: &Descriptors) -> Answer<Vec<(i32, Held, Access)>> {
        let mut list = Vec::new();
        for (fd, descriptor) in &descriptors.0 {
            let id = descriptor.description;
            let description = self.descriptions.get(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
            let access = description.opened.access;
            let held = match description.target {
                Target::Node(node) | Target::Fifo { node, .. } => Held::Node { node, description: id },
                Target::PipeRead(pipe) | Target::PipeWrite(pipe) => Held::Unnamed(Unnamed::Pipe(pipe)),
                Target::Outside(number) => Held::Unnamed(Unnamed::Outside { number, access }),
                Target::Socket(id) | Target::Inet(id) | Target::Route(id) => Held::Unnamed(Unnamed::Socket(id)),
                Target::Counter(_) => Held::Unnamed(Unnamed::Counter),
                Target::Watcher(_) => Held::Unnamed(Unnamed::Watcher),
            };
            list.push((*fd, held, access));
        }
        Ok(list)
    }

    /// パイプの権限。
    pub(crate) fn pipe_mode(&self, id: u64) -> Answer<u16> {
        self.pipes.get(&id).map(|pipe| pipe.mode).ok_or(Failure::Broken("パイプが無い"))
    }

    /// `target` がパイプなら、両側の開き方を数え直す。
    pub(crate) fn recount(&mut self, target: Target) {
        let (Target::PipeRead(id) | Target::PipeWrite(id)) = target else { return };
        let (read, write) = self.sides(id);
        if let Some(pipe) = self.pipes.get_mut(&id) {
            (pipe.read, pipe.write) = (read, write);
        }
    }

    /// 記述子。
    fn descriptor(&self, fd: i32) -> Answer<Descriptor> {
        self.descriptors.0.get(&fd).copied().ok_or(BAD)
    }

    /// 記述子の指す、開いたもの。
    pub(crate) fn description(&self, fd: i32) -> Answer<Description> {
        let id = self.descriptor(fd)?.description;
        self.descriptions.get(&id).copied().ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// 記述子の指す、開いたものの番号。
    pub(crate) fn description_id(&self, fd: i32) -> Answer<u64> {
        Ok(self.descriptor(fd)?.description)
    }

    /// 記述子の指す、開いたものを変えるために借りる。
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<&mut Description, Failure>)]
    pub(crate) fn description_mut(&mut self, fd: i32) -> Answer<&mut Description> {
        let id = self.descriptor(fd)?.description;
        self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// 記述子 `fd` の指す開いたものに、内容の写し `text` を持たせる。
    pub(crate) fn keep(&mut self, fd: i32, text: Vec<u8>) -> Answer<()> {
        let id = self.descriptors.0.get(&fd).ok_or(BAD)?.description;
        self.kept.insert(id, text);
        Ok(())
    }

    /// 記述子 `fd` の指す開いたものの持つ、内容の写し。
    pub(crate) fn kept(&self, fd: i32) -> Option<&[u8]> {
        let id = self.descriptors.0.get(&fd)?.description;
        self.kept.get(&id).map(Vec::as_slice)
    }

    /// 記述子を閉じる。最後の一つなら、開いたものが無くなる。
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<Option<(u64, Target)>, Failure>)]
    pub(crate) fn close(&mut self, fd: i32) -> Answer<Option<(u64, Target)>> {
        let id = self.descriptors.0.remove(&fd).ok_or(BAD)?.description;
        self.changes = self.changes.saturating_add(1);
        let description = self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
        description.holders = description.holders.checked_sub(1).ok_or(Failure::Broken("記述子の数が足りない"))?;
        if description.holders != 0 {
            return Ok(None);
        }
        let target = description.target;
        self.descriptions.remove(&id);
        self.kept.remove(&id);
        for interests in self.watchers.values_mut() {
            interests.forget(id);
        }
        self.leave(target);
        Ok(Some((id, target)))
    }

    /// 開いたものが一つ無くなったパイプの、両側の開き方を数え直す。両側が無くなればパイプを放す。
    fn leave(&mut self, target: Target) {
        let id = match target {
            Target::PipeRead(id) | Target::PipeWrite(id) | Target::Fifo { pipe: id, .. } => id,
            Target::Counter(id) => {
                self.counters.remove(&id);
                return;
            }
            Target::Watcher(id) => {
                self.watchers.remove(&id);
                return;
            }
            Target::Route(id) => {
                self.routes.remove(&id);
                self.datagrams.close(id);
                return;
            }
            Target::Inet(id) => {
                if let Some(Parting { lingers, finished, told: (peer, arrived) }) = self.streams.close(id) {
                    if lingers && let Some(remote) = self.internet_remote(id) {
                        let local = self.internet_local(id);
                        self.ports.linger(id, local, remote, finished);
                    }
                    match arrived {
                        Arrived::End => self.finish_arrived(peer),
                        Arrived::Reset => self.ports.forget_remnant(peer),
                    }
                }
                self.forget(id);
                // (受け付けを待つ接続は切れる)
                for waiting in self.listeners.close(id) {
                    self.streams.abort(waiting);
                    self.forget(waiting);
                }
                // (列の空きを待つ接続は断られる)
                while let Some((client, _)) = self.attempts.waiting_for(id) {
                    self.attempts.set(client, Attempt::Failed { why: Unreached::Refused, told: false });
                }
                return;
            }
            Target::Socket(id) => {
                self.sockets.remove(&id);
                let bound = self.bound.remove(&id);
                if let Some(node) = bound.as_ref().and_then(Bound::node) {
                    self.released.push(node);
                }
                let name = bound.map(|bound| bound.path);
                self.mail.close(id, name.clone());
                self.pairs.leave(id, name);
                // (受け付けを待つ接続は切れる)
                for waiting in self.listeners.close(id) {
                    self.sockets.remove(&waiting);
                    let name = self.bound.remove(&waiting).map(|bound| bound.path);
                    self.pairs.abandon(waiting, name);
                }
                return;
            }
            Target::Node(_) | Target::Outside(_) => return,
        };
        let (read, write) = self.sides(id);
        if let Some(pipe) = self.pipes.get_mut(&id) {
            (pipe.read, pipe.write) = (read, write);
        }
        self.pipes.retain(|_, pipe| pipe.read || pipe.write);
        // (閉じた側は、旗を問わずに両側を起こす)
        self.wake(id, Side::Both, u32::MAX);
        let pipes = &self.pipes;
        self.fifos.retain(|_, pipe| pipes.contains_key(pipe));
    }

    /// パイプ `id` を読む向きと書く向きに、開いたものがあるか。
    fn sides(&self, id: u64) -> (bool, bool) {
        let mut sides = (false, false);
        for description in self.descriptions.values() {
            match description.target {
                Target::PipeRead(pipe) if pipe == id => sides.0 = true,
                Target::PipeWrite(pipe) if pipe == id => sides.1 = true,
                Target::Fifo { pipe, .. } if pipe == id => {
                    sides.0 |= description.opened.access.reads();
                    sides.1 |= description.opened.access.writes();
                }
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) => {}
            }
        }
        sides
    }

    /// 名前つきパイプ `node` を読む向きに開いたものがあるか。
    pub(crate) fn is_read(&self, node: NodeId) -> bool {
        self.fifos.get(&node).and_then(|id| self.pipes.get(id)).is_some_and(|pipe| pipe.read)
    }

    /// 名前つきパイプ `node` を `access` の向きに開くものの指す先を作る。続けて [`Table::open`] で開く。
    #[flux_rs::spec(fn(&mut Self, NodeId, Access, Time) -> Result<Target, Failure>)]
    pub(crate) fn join(&mut self, node: NodeId, access: Access, now: Time) -> Answer<Target> {
        let id = if let Some(id) = self.fifos.get(&node) { *id } else {
            let id = self.fresh()?;
            let mut pipe = Pipe::new(now);
            (pipe.read, pipe.write) = (false, false);
            self.pipes.insert(id, pipe);
            self.fifos.insert(node, id);
            id
        };
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let quiet = match (access.reads(), access.writes()) {
            (true, false) if !pipe.write => pipe.writers,
            (false, true) if !pipe.read => pipe.readers,
            _ => u64::MAX,
        };
        if access.reads() {
            (pipe.read, pipe.readers) = (true, pipe.readers.saturating_add(1));
        }
        if access.writes() {
            (pipe.write, pipe.writers) = (true, pipe.writers.saturating_add(1));
        }
        Ok(Target::Fifo { node, pipe: id, quiet })
    }

    /// 名前つきパイプの相手が、居るか、開いた後に一度でも来たか。他のものは常に真。
    pub(crate) fn partnered(&self, fd: i32) -> Answer<bool> {
        let description = self.description(fd)?;
        let Target::Fifo { pipe, quiet, .. } = description.target else { return Ok(true) };
        let pipe = self.pipes.get(&pipe).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(match (description.opened.access.reads(), description.opened.access.writes()) {
            (true, false) => pipe.write || pipe.writers != quiet,
            (false, true) => pipe.read || pipe.readers != quiet,
            _ => true,
        })
    }

    /// パイプか名前つきパイプを指す記述子なら、入っているバイト数。
    pub(crate) fn queued(&self, fd: i32) -> Option<usize> {
        match self.description(fd).ok()?.target {
            Target::PipeRead(id) | Target::PipeWrite(id) | Target::Fifo { pipe: id, .. } => self.pipes.get(&id).map(Pipe::waiting),
            Target::Socket(id) => self.mail.waiting(id).or_else(|| self.pairs.waiting(id)),
            Target::Inet(id) if self.streams.holds(id) => Some(self.streams.waiting(id)),
            // (伝文は先頭の一つの長さ。無ければ 0)
            Target::Inet(id) => (self.internet.get(&id)?.kind == SocketKind::Datagram).then(|| self.datagrams.front(id).map(|datagram| datagram.data.len()).absent(Absent::Empty, 0)),
            Target::Route(id) => Some(self.datagrams.front(id).map(|datagram| datagram.data.len()).absent(Absent::Empty, 0)),
            Target::Node(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) => None,
        }
    }

    /// 名前つきパイプを読む向きの様子。書く側が一度も来ていないうちは、終わりを知らせない。
    pub(crate) fn fifo_ready(&self, id: u64, quiet: u64, access: Access, rules: &Rules) -> Answer<Ready> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let read = access.reads() && pipe.waiting() > 0;
        let ended = access.reads() && !pipe.write && pipe.writers != quiet;
        let write = access.writes() && pipe.free(rules.pipe)? > 0;
        let unread = access.writes() && !pipe.read;
        Ok(Ready { read, write, ended, unread, banded: false, shut: false })
    }

    /// 空いている番号 `to` で、`fd` の開いたものを分け合う。
    #[flux_rs::spec(fn(&mut Self, i32, i32, bool) -> Result<(), Failure>)]
    pub(crate) fn share(&mut self, fd: i32, to: i32, close_on_exec: bool) -> Answer<()> {
        let id = self.descriptor(fd)?.description;
        let description = self.description_mut(fd)?;
        description.holders = description.holders.saturating_add(1);
        self.descriptors.hold(to);
        self.descriptors.0.insert(to, Descriptor { description: id, close_on_exec });
        self.changes = self.changes.saturating_add(1);
        Ok(())
    }

    /// 番号が開いているか。
    pub(crate) fn is_open(&self, fd: i32) -> bool {
        self.descriptors.0.contains_key(&fd)
    }

    /// `first` から `last` までの開いている記述子。
    pub(crate) fn between(&self, first: i32, last: i32) -> Vec<i32> {
        if first > last { Vec::new() } else { self.descriptors.0.range(first..=last).map(|(fd, _)| *fd).collect() }
    }

    /// `exec` で閉じるか。
    pub(crate) fn closes_on_exec(&self, fd: i32) -> Answer<bool> {
        Ok(self.descriptor(fd)?.close_on_exec)
    }

    /// `exec` で閉じるかを決める。
    #[flux_rs::spec(fn(&mut Self, i32, bool) -> Result<(), Failure>)]
    pub(crate) fn set_close_on_exec(&mut self, fd: i32, close: bool) -> Answer<()> {
        self.descriptors.0.get_mut(&fd).ok_or(BAD)?.close_on_exec = close;
        Ok(())
    }

    /// パイプを作り、読む側と書く側を開く。
    #[flux_rs::spec(fn(&mut Self, Time) -> Result<(i32, i32), Failure>)]
    pub(crate) fn pipe(&mut self, now: Time) -> Answer<(i32, i32)> {
        let read = self.lowest(0)?;
        let write = self.lowest(read.saturating_add(1))?;
        let id = self.fresh()?;
        self.pipes.insert(id, Pipe::new(now));
        let opened = |access| Opened { access, status: Status::NONE, written: false, kept: 0 };
        self.open(read, Target::PipeRead(id), opened(Access::Read), false)?;
        self.open(write, Target::PipeWrite(id), opened(Access::Write), false)?;
        Ok((read, write))
    }

    /// パイプの様子。
    pub(crate) fn pipe_state(&self, id: u64) -> Answer<Shown> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(Shown::Pipe { number: id, mode: pipe.mode, waiting: pipe.waiting(), times: pipe.times })
    }

    /// パイプの権限を変える。
    #[flux_rs::spec(fn(&mut Self, u64, u16, Time) -> Result<(), Failure>)]
    pub(crate) fn set_pipe_mode(&mut self, id: u64, mode: u16, now: Time) -> Answer<()> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        pipe.mode = mode;
        pipe.times.changed = now;
        Ok(())
    }

    /// パイプの時刻を変える。
    #[flux_rs::spec(fn(&mut Self, u64, Touch, Time) -> Result<(), Failure>)]
    pub(crate) fn touch_pipe(&mut self, id: u64, touch: Touch, now: Time) -> Answer<()> {
        self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?.times.touch(touch, now);
        Ok(())
    }

    /// macOS の fstat が示すパイプの時刻: 読む側は最後に読んだ時、書く側は作った時が読んだ時刻。内容と状態を変えた時刻は
    /// 最後に書いた時で、作った時刻は無い。
    pub(crate) fn pipe_times(&self, id: u64, reader: bool) -> Answer<Times> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let accessed = if reader { pipe.times.accessed } else { pipe.times.born };
        Ok(Times { accessed, modified: pipe.times.modified, changed: pipe.times.modified, born: Time::default() })
    }

    /// パイプを読んだか書いた時刻を残す。
    pub(crate) fn stamp_pipe(&mut self, id: u64, written: bool, now: Time) -> Answer<()> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if written {
            pipe.times.modified = now;
        } else {
            pipe.times.accessed = now;
        }
        Ok(())
    }

    /// パイプの読む側の様子。
    pub(crate) fn readable(&self, id: u64) -> Answer<Ready> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(Ready { read: pipe.waiting() > 0, write: false, ended: !pipe.write, unread: false, banded: false, shut: false })
    }

    /// パイプの書く側の様子。
    ///
    /// # 契約
    /// - 拒む: パイプが無ければ内部の食い違い、空きの分からない量が入っていれば、確かめていない使い方として止める
    /// - 後: 空いているページがあれば書け、読む側が無ければそのことも示す @test(pipes_match_linux)
    pub(crate) fn writable(&self, id: u64, rules: &Rules) -> Answer<Ready> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        Ok(Ready { read: false, write: pipe.free(rules.pipe)? > 0, ended: false, unread: !pipe.read, banded: false, shut: false })
    }

    /// パイプから読む。
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8], &Rules) -> Result<usize, Failure>)]
    pub(crate) fn take(&mut self, id: u64, out: &mut [u8], rules: &Rules) -> Answer<usize> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if pipe.waiting() == 0 && pipe.write && !out.is_empty() {
            return Err(Refusal::WouldBlock.into());
        }
        let full = pipe.free(rules.pipe).is_ok_and(|free| free == 0);
        let taken = pipe.take(out);
        // (書く側は、一杯だったパイプが空いたときに起きる)
        if full && taken > 0 {
            self.wake(id, Side::Write, WRITTEN_OUT);
        }
        Ok(taken)
    }

    /// パイプの先頭のページに残っている内容を写す。読んだことにはしない。
    #[flux_rs::spec(fn(&Self, u64, &mut [u8]) -> Result<usize, Failure>)]
    pub(crate) fn look(&self, id: u64, out: &mut [u8]) -> Answer<usize> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if pipe.waiting() == 0 && pipe.write && !out.is_empty() {
            return Err(Refusal::WouldBlock.into());
        }
        Ok(pipe.look(out))
    }

    /// 書けるパイプか。
    fn read_pipe(&self, id: u64, rules: &Rules) -> Answer<&Pipe> {
        let pipe = self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?;
        match rules.manner {
            Manner::Xnu if !pipe.read => Err(Failure::Unmeasured(Case::NoReader)),
            Manner::Linux if !pipe.read => Err(Refusal::NoReader.into()),
            Manner::Xnu | Manner::Linux => Ok(pipe),
        }
    }

    /// パイプへ `len` バイトを書くときに、待たずに入る分。
    pub(crate) fn vacancy(&self, id: u64, len: usize, rules: &Rules) -> Answer<Room> {
        self.read_pipe(id, rules)?.vacancy(len, rules.pipe)
    }

    /// パイプへ、ファイルの `at` からのページを並べる。
    #[flux_rs::spec(fn(&mut Self, u64, &[u8], u64, &Rules) -> Result<usize, Failure>)]
    pub(crate) fn lay(&mut self, id: u64, data: &[u8], at: u64, rules: &Rules) -> Answer<usize> {
        let free = self.read_pipe(id, rules)?.free(rules.pipe)?;
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        let laid = pipe.lay(data, at, free);
        if laid > 0 {
            self.wake(id, Side::Read, READABLE_NOW);
        }
        Ok(laid)
    }

    /// パイプへ書く。`asked` は、頼まれた全体の長さ (ページへの分かれ方はそれで決まる)。
    #[flux_rs::spec(fn(&mut Self, u64, &[u8], usize, &Rules) -> Result<(), Failure>)]
    pub(crate) fn give(&mut self, id: u64, data: &[u8], asked: usize, rules: &Rules) -> Answer<()> {
        if data.is_empty() && rules.manner == Manner::Linux {
            return Ok(());
        }
        let room = self.read_pipe(id, rules)?.vacancy(asked, rules.pipe)?;
        if room.total < data.len() {
            return Err(Refusal::WouldBlock.into());
        }
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        pipe.push(data, room);
        if !data.is_empty() {
            self.wake(id, Side::Read, READABLE_NOW);
        }
        Ok(())
    }

    /// 木の中の `id` を、書けるように開いたものがあるか。
    pub(crate) fn writes(&self, id: NodeId) -> bool {
        self.descriptions.values().any(|description| description.target == Target::Node(id) && description.opened.access.writes())
    }

    /// 今のプロセスの記述子の写しを作る。写しも、同じ開いたものを分け合う。
    pub(crate) fn duplicate(&mut self) -> Answer<Descriptors> {
        for descriptor in self.descriptors.0.values() {
            let description = self.descriptions.get_mut(&descriptor.description).ok_or(Failure::Broken("記述子の指すものが無い"))?;
            description.holders = description.holders.checked_add(1).ok_or(Failure::Broken("記述子の数が多すぎる"))?;
        }
        let mut copy = self.descriptors.clone();
        // (写す表の大きさは、開いている最も大きい番号から決め直す)
        copy.1 = 0;
        let last = copy.0.keys().next_back().copied();
        if let Some(last) = last {
            let needed = u32::try_from(last).map_err(|_| Failure::Broken("負の記述子"))?.saturating_add(1).next_multiple_of(FIRST_SIZE);
            copy.hold(needed.saturating_sub(1).cast_signed());
        }
        Ok(copy)
    }

    /// 今のプロセスの記述子を `descriptors` にし、前のものを返す。
    pub(crate) const fn replace(&mut self, descriptors: Descriptors) -> Descriptors {
        std::mem::replace(&mut self.descriptors, descriptors)
    }

    /// 実行するファイルを替えるときに閉じる記述子。
    pub(crate) fn closing(&self) -> Vec<i32> {
        let mut closing = Vec::new();
        for (fd, descriptor) in &self.descriptors.0 {
            if descriptor.close_on_exec {
                closing.push(*fd);
            }
        }
        closing
    }

    /// `others` の他のプロセスの記述子も合わせて、表が互いに合っているかを確かめ、木の中の使っているものを返す。
    pub(crate) fn audit(&self, others: &[&Descriptors]) -> Answer<Vec<NodeId>> {
        let mut nodes = Vec::new();
        let mut every = Vec::new();
        for descriptors in std::iter::once(&self.descriptors).chain(others.iter().copied()) {
            for (fd, descriptor) in &descriptors.0 {
                every.push((*fd, descriptor.description));
            }
        }
        for (id, description) in &self.descriptions {
            let holders = every.iter().filter(|used| used.1 == *id).count();
            if holders == 0 || holders != description.holders || description.offset < 0 {
                return Err(Failure::Broken("開いたものの、記述子の数か位置"));
            }
            if let Target::Node(node) | Target::Fifo { node, .. } = description.target {
                nodes.push(node);
            }
        }
        for bound in self.bound.values() {
            nodes.extend(bound.node());
        }
        for (id, pipe) in &self.pipes {
            if (pipe.read, pipe.write) != self.sides(*id) || !(pipe.read || pipe.write) || !pipe.is_whole() {
                return Err(Failure::Broken("パイプの両側の開き方か、ページの分かれ方"));
            }
        }
        let known = every.iter().all(|used| self.is_number(used.0) && self.descriptions.contains_key(&used.1));
        if known { Ok(nodes) } else { Err(Failure::Broken("記述子の番号か、指すもの")) }
    }
}
