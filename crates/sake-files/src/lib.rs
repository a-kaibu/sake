//! Unix のファイルの意味。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | `name` | 名前の区切りと比べ方 |
//! | `tree` | ディレクトリの木: 名前をたどる、つなぐ、外す、使われなくなったものを放す |
//! | `table` | 開いたファイルとパイプと記述子の表 |
//! | `counter` | 数を数える口 (Linux の eventfd) |
//! | `open` | 開いたものへの操作 (open・read・write・lseek・dup など) |
//! | `contents` | 記述子に依らずに内容を見る口 (メモリへの対応づけ) |
//! | `watched` | 見張っているファイル: 見張り終えるまで保ち、変わった所を覚える |
//! | `path` | 名前への操作 (stat・mkdir・link・unlink・rename など) |
//! | `program` | プログラムを実行するためにファイルを引く、動いているプログラム、`/proc` |
//! | `processes` | 木と開いたものを分け合う、幾つかのプロセス |
//! | `linux` | 名前への操作のうち、Linux が確かめる順 |
//! | [`store`] | 内容の置き場所。ホストが持てるように、口だけを決める |
//!
//! システムコールの番号・引数の詰め方・旗のビット・errno の番号は OS の層が持ち、ここには無い。OS ごとに違う意味は
//! [`Rules`] で受け取る。本物で確かめていない使い方は、答えを作らずに [`Failure::Unmeasured`] で返す。
//!
//! macOS の規則は、本物の macOS 26 が 14,509 件の操作の列に出した答え (komodaru/kikizake の mac/、tests/macos) と
//! 全て一致する。Linux の規則は、その場で本物の Linux の tmpfs と比べる (crates/sake-linux/tests)。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

mod attributes;
mod audit;
mod bound;
mod contents;
mod counter;
mod directory;
mod epoll;
mod held;
mod interest;
mod listener;
mod lent;
mod linux;
mod lock;
mod listing;
mod mapped;
mod mounting;
mod name;
mod namespace;
mod notice;
mod notifier;
mod ring;
mod open;
mod datagram;
mod remote;
mod route;
mod hosted;
mod internet;
mod owner;
mod path;
#[cfg(kani)]
mod proofs;
mod refusal;
mod reached;
mod rules;
mod pidfd;
mod pipe;
mod placed;
mod processes;
mod program;
mod descriptors;
mod details;
mod shown;
mod spelled;
pub mod store;
mod table;
mod terminal;
mod times;
mod touch;
mod told;
mod tree;
mod volume;
mod watched;

pub use self::lent::Lent;
pub use self::listener::Listening;
pub use held::Holding;
pub use terminal::{Aim, Claim, Claimant, Ending, Handover, Raise, Raised, Waking};
pub use table::Signaling;
pub use crate::epoll::{Happening, Stirred, Watch, Watchable};
pub use crate::ring::{Heard, RingWatched};
pub use crate::refusal::{Answer, Case, Failure, Refusal};
pub use crate::rules::{DirectoryLinks, DirectorySize, Identity, Manner, NewGroup, Reading, Rules, Start};
pub use crate::interest::Interest;
pub use placed::Hosted;
pub use attributes::{Carrier, Placing};
pub use datagram::Arrival;
pub use remote::{Dialer, RemoteSocket, Wire};
pub use sake_net_core::inet::outbound::{Letter, Outbound, Stalled};
pub use sake_net_core::inet::attempts::Unreached;
pub use sake_net_core::inet::Transport;
pub use internet::{Facts, Family, Joining};
pub use sake_net_core::inet::Group;
pub use route::RouteKind;
pub use crate::contents::FileId;
pub use crate::counter::{Arming, Counting, Due, Moment, Remaining, Timeline};
pub use crate::listing::{Dirent, Dirents, Listed};
pub use crate::lock::{Extent, Found, ListedLock, Lock, LockKind, Waiter, RecordOwner, Taken, Wanted};
pub use crate::name::Names;
pub use crate::namespace::{Namespace, Space};
pub use crate::notice::{Change, Entry, Notice, Under};
pub use crate::notifier::{Filled, Sought};
pub use crate::open::{Carried, Create, Installed, LastLink, Onto, Open, Part, Tmpfile, Whence};
pub use crate::path::{From, Links, Path, Replace, Special};
pub use crate::pipe::{Capacity, Room};
pub use crate::processes::Process;
pub use crate::program::Program;
pub use crate::table::{Access, Credentials, Opened, Status, TcpOptions};
pub use crate::times::{Stamp, Time, Times, Touch};
pub use crate::bound::SocketName;
pub use crate::bound::{Datagram, Reception};
pub use crate::hosted::{HostListener, HostSocket};
pub use sake_net_core::inet::{Endpoint, InternetRow, InternetState};
pub use sake_net_core::local::{Ready, Shut, SocketLink};
pub use crate::shown::{Device, Kind, Shown, SocketKind, SocketRow, Stat, outside_number, pipe_number};
pub use crate::descriptors::Unnamed;
pub use crate::program::AddressSpace;
pub use crate::mapped::Mapped;
pub use crate::owner::{Ownership, owned};
pub use crate::details::{Detail, Details, Holder};
pub use crate::tree::{Fixed, IdFile, Identifier, Ipc, IpcLimit, MountList, Told};
pub use crate::watched::Watched;
pub use crate::volume::{Counts, Mounted};
pub use crate::mounting::{Attachment, Detaching, AttachedVolume, BuiltPart};
pub use crate::tree::mounts::{Locking, MountFlags};
pub use crate::tree::{Recursion, Temporary};

use sake_ordered::BTreeMap;

use crate::processes::Own;
use crate::store::Store;
use crate::table::{Descriptors, Table};
use crate::tree::{RIGHTS, Tree};
use crate::watched::Kept;

/// 幾つかのプロセスの分け合うファイル。操作は、いつも今のプロセスのもの。内容は `S` が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files<S> {
    rules: Rules,
    /// 今のプロセスのもの。
    own: Own,
    /// 今でないプロセスのもの。
    others: BTreeMap<Process, (Own, Descriptors)>,
    /// 終わって受け取られていないプロセスの持っていた端末。
    departed: BTreeMap<Process, (u32, u32)>,
    /// どのプロセスが今かも、木が持つ。
    tree: Tree,
    table: Table,
    store: Kept<S>,
}

impl<S: Store> Files<S> {
    /// 空の根のディレクトリに居る、記述子の無いプロセス。
    ///
    /// # 契約
    /// - 後: 根が今のディレクトリで、開いているものは無い @test(every_case_answers_as_macos_did)
    #[must_use]
    pub fn new(rules: Rules, start: Start, store: S) -> Files<S> {
        let mut tree = Tree::new(start.root, start.mode, start.now, start.process);
        tree.hold(Tree::ROOT);
        Files { rules, own: Own { identity: start.identity, mask: start.mask, terminal: None, overridden: None, size_limit: u64::MAX }, others: BTreeMap::new(), departed: BTreeMap::new(), tree, table: Table::new(start.descriptors), store: Kept::new(store) }
    }

    /// この後の操作の時刻を決める。
    ///
    /// # 契約
    /// - 後: 次に決めるまで、読み書きと変更は `now` に起きる @test(times_match_linux)
    pub fn set_now(&mut self, now: Time) {
        self.tree.set_now(now);
        // (閉じた接続の残した番地と port は、時刻で消える)
        if let Ok(seconds) = u64::try_from(now.seconds) {
            self.table.ports_mut().advance(seconds);
        }
    }

    /// 今の利用者。
    ///
    /// # 契約
    /// - 後: 作った時に決めた利用者 @test(sake-mac::calls calls::stat_and_times_reach_the_guest)
    pub const fn identity(&self) -> Identity {
        self.own.identity
    }

    /// 今のプロセスの番号。
    ///
    /// # 契約
    /// - 後: 作った時か、[`Files::switch`] で替えた先の番号 @test(sake-mac::calls calls::a_process_is_who_it_says)
    #[must_use]
    pub const fn process(&self) -> Process {
        self.tree.process()
    }

    /// umask を変え、前の値を返す。
    ///
    /// # 契約
    /// - 後: 作るものから `mask` の権限を外す。戻り値は前の値 @test(every_case_answers_as_macos_did)
    #[flux_rs::spec(fn(&mut Self, u16) -> u16)]
    pub const fn umask(&mut self, mask: u16) -> u16 {
        let kept = match self.rules.manner {
            Manner::Xnu => 0o7777,
            Manner::Linux => RIGHTS,
        };
        std::mem::replace(&mut self.own.mask, mask & kept)
    }

}

/// `value` と `most` の小さい方。
///
/// # 契約
/// - 後: `most` を超えない。`usize` に入らない値は `most` より大きい @test(sake_files::tests::capped_lengths)
#[flux_rs::spec(fn(u64, most: usize) -> usize{n: n <= most})]
pub(crate) fn at_most(value: u64, most: usize) -> usize {
    match usize::try_from(value) {
        Ok(value) => value.min(most),
        Err(std::num::TryFromIntError { .. }) => most,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::at_most;
    use crate::store::InMemory;
    use crate::{Files, Identity, Process, Rules, Start, Time};

    /// 読み書きの向きで、名前の指すものをそのまま開く開き方。
    pub(crate) const fn read_write() -> crate::Open {
        crate::Open { access: crate::Access::ReadWrite, status: crate::Status::NONE, create: crate::Create::No, link: crate::LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
    }

    /// 試験で使う、空の Linux のファイル系。
    pub(crate) fn files() -> Files<InMemory> {
        let identity = Identity { user: 1000, group: 1000 };
        Files::new(Rules::LINUX, Start { process: Process(2), identity, root: identity, mode: 0o755, mask: 0, descriptors: 16, now: Time::default() }, InMemory::new(1 << 16))
    }

    #[test]
    fn capped_lengths() {
        assert_eq!(at_most(0, 4), 0);
        assert_eq!(at_most(4, 4), 4);
        assert_eq!(at_most(5, 4), 4);
        assert_eq!(at_most(u64::MAX, usize::MAX), usize::MAX);
    }
}
