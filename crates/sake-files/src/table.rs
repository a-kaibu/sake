//! 開いたファイルとパイプと記述子の表。
//!
//! 位置・向き・状態の旗は、開いたもの (open file description) が持ち、`dup` した記述子が分け合う。`exec` で閉じるかだけを
//! 記述子が持つ。

mod audit;
mod kinds;
mod options;
mod status;

mod new;
mod notify;
mod group;
mod internet;
mod remote;
mod local;
mod descriptors;
mod entry;
mod held;
mod mapped;
mod pipes;
mod passing;
mod rings;

pub use self::status::{Access, Status};
pub use self::notify::Signaling;
pub use self::kinds::{Credentials, TcpOptions};
pub(crate) use self::kinds::{Bound, Claim, Linked, Route, Socket};
use sake_net_core::inet::Ports;
use sake_net_core::inet::attempts::Attempts;
use sake_net_core::inet::datagrams::Datagrams;
use sake_net_core::inet::streams::Streams;
use sake_net_core::local::{Listeners, Mail, Pairs};
use sake_ordered::{BTreeMap, BTreeSet};

use crate::{Failure, Identity, Refusal};
use crate::counter::Counter;
use crate::terminal::{Raised, Terminal};
use crate::program::Program;
use sake_tty_core::End;
use crate::interest::Interests;
use crate::pipe::Pipe;
use crate::tree::NodeId;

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
    /// ファイルの見張り (inotify)。知らせの列は OS の層が持つ。
    Notifier(u64),
    /// 利用者とカーネルが分け合う輪。内容は OS の層が持つ。
    Ring(u64),
    /// プロセスを指す記述子 (pidfd)。
    Process(u64),
    /// seccomp の通知の記述子。知らせの列は OS の層が持つ。
    Listener(u64),
    /// 疑似端末の片側。
    Terminal {
        /// 開いた名前の指すもの。
        node: NodeId,
        /// 端末の番号。
        number: u32,
        /// どちらの側か。
        end: End,
    },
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
pub(crate) struct Descriptors(BTreeMap<i32, Descriptor>, u32, u64, i32);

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
    /// 次に開くものを見えない番号に置くか。
    diverted: bool,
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
    pub(crate) counters: BTreeMap<u64, Counter>,
    /// 呼んでいるスレッドに残っているシグナル。シグナルを読む口が読めるかを決める。
    pub(crate) pending_signals: u64,
    /// ファイルの見張りと、読める知らせがあるか。
    notifiers: BTreeMap<u64, bool>,
    /// 輪の番号と、作った利用者。
    rings: BTreeMap<u64, Identity>,
    /// プロセスを指す記述子の相手。
    pub(crate) watched_processes: BTreeMap<u64, crate::pidfd::Watched>,
    /// seccomp の通知の記述子の、番号ごとの待たずにできること。
    pub(crate) listening: BTreeMap<u64, sake_net_core::local::Ready>,
    /// 疑似端末。
    pub(crate) terminals: BTreeMap<u32, Terminal>,
    /// 元側が閉じて、外す従属側の名前。
    pub(crate) unplugged: Vec<Program>,
    /// 端末の起こした、まだ配っていないシグナル。
    pub(crate) raised: Vec<Raised>,
    /// 開いたものごとの、知らせの送り先。
    notifications: BTreeMap<u64, Signaling>,
    /// 送りが入り切らず、空きを知らせる約束の流れのソケット。
    starved: BTreeSet<u64>,
    /// epoll の見張る物。
    watchers: BTreeMap<u64, Interests>,
    networked: Option<[u8; 4]>,
    /// ホストが持つ、外の相手の側の流れの端。
    remote: Vec<u64>,
    /// 名前の付いたソケット。
    bound: BTreeMap<u64, Bound>,
    /// 名前の節のうち、放すもの。
    released: Vec<NodeId>,
    /// 届かなくなった (受け手の閉じた) 開いたもの。持つものを一つ減らして片付ける。
    orphaned: Vec<u64>,
    /// 記述子ではないものが持つ、開いたもの。
    held: Vec<u64>,
    /// 次に選ぶ、名前の無い名前の番号。
    names: u32,
    listeners: Listeners,
    /// 開いている名前つきパイプの、内容を持つパイプ。
    fifos: BTreeMap<NodeId, u64>,
    next: u64,
    /// 記述子の指すものが変わった回数。
    changes: u64,
    mappings: mapped::Mappings,
    pub(crate) locks: crate::lock::Locks,
    pub(crate) records: crate::lock::Records,
    /// 鍵を取った順とプロセスと、待っているスレッド。
    pub(crate) noted: crate::lock::Noted,
}

/// パイプに内容が入ったときの起こしの旗 (`EPOLLIN | EPOLLRDNORM`)。
pub(crate) const READABLE_NOW: u32 = 0x41;
/// パイプが空いたときの起こしの旗 (`EPOLLOUT | EPOLLWRNORM`)。
pub(crate) const WRITTEN_OUT: u32 = 0x104;

/// 記述子が指していない番号。
const BAD: Failure = Failure::Refused(Refusal::BadDescriptor);

impl Table {
}

impl Table {
    /// 開いている記述子の番号。
    pub(crate) fn numbers(&self) -> Vec<i32> {
        self.matching(false)
    }

    /// 実行するファイルを替えるときに閉じる記述子。
    pub(crate) fn closing(&self) -> Vec<i32> {
        self.matching(true)
    }

    /// 開いている記述子の番号。`closing` なら、閉じる印のあるものだけ。
    fn matching(&self, closing: bool) -> Vec<i32> {
        let mut found = Vec::new();
        for (fd, descriptor) in &self.descriptors.0 {
            if descriptor.close_on_exec || !closing {
                found.push(*fd);
            }
        }
        found
    }
}
