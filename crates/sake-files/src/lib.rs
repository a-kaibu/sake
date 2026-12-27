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
mod bound;
mod contents;
mod counter;
mod directory;
mod epoll;
mod interest;
mod linux;
mod listing;
mod mapped;
mod name;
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
mod pipe;
mod processes;
mod program;
mod descriptors;
mod shown;
pub mod store;
mod table;
mod times;
mod touch;
mod tree;
mod volume;
mod watched;

pub use crate::epoll::{Happening, Watch, Watchable};
pub use crate::interest::Interest;
pub use attributes::{Carrier, Placing};
pub use datagram::Arrival;
pub use remote::{Dialer, RemoteSocket, Wire};
pub use sake_net_core::inet::outbound::{Letter, Outbound, Stalled};
pub use sake_net_core::inet::attempts::Unreached;
pub use sake_net_core::inet::Transport;
pub use internet::{Facts, Family};
pub use route::RouteKind;
pub use crate::contents::FileId;
pub use crate::counter::Counting;
pub use crate::listing::{Dirent, Dirents, Listed};
pub use crate::name::Names;
pub use crate::open::{Create, LastLink, Onto, Open, Part, Whence};
pub use crate::path::{From, Path, Replace, Special};
pub use crate::pipe::{Capacity, Room};
pub use crate::processes::Process;
pub use crate::program::Program;
pub use crate::table::{Access, Opened, Status};
pub use crate::times::{Stamp, Time, Times, Touch};
pub use crate::bound::SocketName;
pub use crate::bound::{Datagram, Reception};
pub use crate::hosted::{HostListener, HostSocket};
pub use sake_net_core::inet::{Endpoint, InternetRow, InternetState};
pub use sake_net_core::local::{Ready, Shut, SocketLink};
pub use crate::shown::{Device, Kind, Shown, SocketKind, SocketRow, Stat, outside_number, pipe_number};
pub use crate::descriptors::Unnamed;
pub use crate::mapped::Mapped;
pub use crate::owner::{Ownership, owned};
pub use crate::tree::{Fixed, Told};
pub use crate::watched::Watched;
pub use crate::volume::{Counts, Mounted};

use sake_net_core::local::Trouble;
use sake_ordered::BTreeMap;

use crate::processes::Own;
use crate::store::Store;
use crate::table::{Descriptors, Table};
use crate::tree::{RIGHTS, Tree};
use crate::watched::Kept;

/// 呼び出しを OS が断る理由。番号は OS の層が付ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 許されない操作 (`EPERM`)。
    NotPermitted,
    /// 無い名前 (`ENOENT`)。
    NoEntry,
    /// 探す内容も隙間も無い (`ENXIO`)。
    NothingThere,
    /// 開いていない記述子か、その向きに使えない記述子 (`EBADF`)。
    BadDescriptor,
    /// 権限が無い (`EACCES`)。
    Denied,
    /// 既に在る (`EEXIST`)。
    Exists,
    /// 名前は使われている (`EADDRINUSE`)。
    AddressInUse,
    /// この機械の番地でない (`EADDRNOTAVAIL`)。
    AddressNotAvailable,
    /// ネットワークに届かない (`ENETUNREACH`)。
    NetworkUnreachable,
    /// 相手の機械に届かない (`EHOSTUNREACH`)。
    HostUnreachable,
    /// 返事が無いまま時間が過ぎた (`ETIMEDOUT`)。
    TimedOut,
    /// 待たない接続を始めた (`EINPROGRESS`)。
    InProgress,
    /// 前の接続の途中 (`EALREADY`)。
    AlreadyInProgress,
    /// 失敗を知らせ終えた接続 (`ECONNABORTED`)。
    ConnectionAborted,
    /// 送り先が無い (`EDESTADDRREQ`)。
    NoDestination,
    /// もうつながっている (`EISCONN`)。
    AlreadyConnected,
    /// 相手のソケットの種類が違う (`EPROTOTYPE`)。
    WrongType,
    /// ディレクトリでない (`ENOTDIR`)。
    NotDirectory,
    /// ディレクトリである (`EISDIR`)。
    IsDirectory,
    /// 引数が誤っている (`EINVAL`)。
    Invalid,
    /// 記述子が足りない (`EMFILE`)。
    TooManyOpen,
    /// 位置を持たない (`ESPIPE`)。
    NotSeekable,
    /// 読む側が全て閉じたパイプ (`EPIPE`)。知らせるシグナルは OS の層が送る。
    NoReader,
    /// 相手が、届いた内容を読み残して閉じた (`ECONNRESET`)。
    ConnectionReset,
    /// 今は読むものが無い (`EAGAIN`)。待つかは OS の層が決める。
    WouldBlock,
    /// シンボリックリンクが多すぎる (`ELOOP`)。
    TooManyLinks,
    /// 空でない (`ENOTEMPTY`)。
    NotEmpty,
    /// 名前が長すぎる (`ENAMETOOLONG`)。
    TooLong,
    /// 使われている (`EBUSY`)。
    Busy,
    /// 位置か大きさが表せない (`EOVERFLOW`)。
    Overflow,
    /// この種類のものにはできない操作 (`ENOTSUP`)。
    NotSupported,
    /// 置き場所が足りない (`ENOSPC`)。
    NoSpace,
    /// 置き場所の失敗 (`EIO`)。
    Io,
    /// その装置にはできない操作 (`ENODEV`)。
    NoDevice,
    /// 相手と繋がっていないソケット (`ENOTCONN`)。
    NotConnected,
    /// 伝文が長すぎる。
    MessageTooLong,
    /// ソケットでない記述子 (`ENOTSOCK`)。
    NotSocket,
    /// 待っている相手が居ない (`ECONNREFUSED`)。
    ConnectionRefused,
    /// ファイルに持てる大きさを超える (`EFBIG`)。
    FileTooLarge,
    /// 動いているプログラムを書こうとしたか、書けるように開いたファイルを実行しようとした (`ETXTBSY`)。
    Running,
    /// 求めた拡張属性が無い (`ENODATA`)。
    NoData,
}

/// 本物の答えをまだ確かめていない使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// 大文字と小文字を区別しない置き場所での、ASCII でない名前。
    NameBytes,
    /// 長さの上限を超える名前。
    LongName,
    /// 根のディレクトリそのものを作る・消す・動かす。
    Root,
    /// `AF_INET` のソケットの、番地と port の他の操作。
    InetOperation,
    /// 特権を持つ利用者。
    Superuser,
    /// POSIX の ACL を置く。
    AccessList,
    /// 読む側が全て閉じたパイプへの書き込み。
    NoReader,
    /// パイプの入れ物より多い書き込み。
    FullPipe,
    /// ソケットの送り側が待ち始めるかもしれない量。
    FullSocket,
    /// 伝文や区切りのあるソケットを相手にする接続。
    MessagePeer,
    /// 端末などの外の口への、ファイルの操作。
    Outside,
    /// 書き込みの終わりが 64 ビットの位置を超える。
    FarWrite,
    /// 在るものを置き換えない、名前の付け替え。
    KeepingRename,
    /// 時刻を頼まれた値にする。
    Times,
    /// ディレクトリの列挙。
    Listing,
    /// `/proc` の、知らない名前か、知っている名前の大きさ・時刻・変更。
    Processes,
}

/// 操作が答えを返せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// OS が断る。
    Refused(Refusal),
    /// 本物の答えを確かめていない。実行を止める。
    Unmeasured(Case),
    /// 名前をたどった先が、名前の無いもの (`/proc/<番号>/fd` のリンクの指すパイプや外の口)。開く・示す・権限を確かめるの他は扱わない。
    Unnamed(Unnamed),
    /// 内部の表が食い違っている。
    Broken(&'static str),
}

impl std::convert::From<Trouble> for Failure {
    fn from(trouble: Trouble) -> Failure {
        match trouble {
            Trouble::NoReader => Refusal::NoReader.into(),
            Trouble::WouldBlock => Refusal::WouldBlock.into(),
            Trouble::ConnectionReset => Refusal::ConnectionReset.into(),
            Trouble::ConnectionRefused => Refusal::ConnectionRefused.into(),
            Trouble::NotConnected => Refusal::NotConnected.into(),
            Trouble::NotPermitted => Refusal::NotPermitted.into(),
            Trouble::MessageTooLong => Refusal::MessageTooLong.into(),
            Trouble::Unmeasured => Failure::Unmeasured(Case::FullSocket),
            Trouble::Broken(what) => Failure::Broken(what),
        }
    }
}

impl std::convert::From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Failure {
        Failure::Refused(refusal)
    }
}

/// 操作の答え。
pub type Answer<T> = Result<T, Failure>;

/// ディレクトリの大きさの示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectorySize {
    /// 空のときの大きさ。
    pub empty: u64,
    /// 名前一つごとに増える大きさ。
    pub each: u64,
}

/// ディレクトリのリンク数の示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryLinks {
    /// 2 と、中の全ての名前の数。
    Entries,
    /// 2 と、中のディレクトリの数。
    Directories,
}

/// 新しいものの属するグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewGroup {
    /// 入れるディレクトリのグループ。
    OfDirectory,
    /// 作る利用者のグループ。入れるディレクトリが set-group-ID なら、そのディレクトリのグループで、ディレクトリは印も受け継ぐ。
    OfCreator,
}

/// 確かめる順と断り方の流儀。値だけでは表せない違いを、カーネルの系統で分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// macOS (XNU)。
    Xnu,
    /// Linux。
    Linux,
}

/// 読んだ時刻の残し方 (置き場所の付け方で決まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 変えた時刻のどちらかより新しくないか、一日以上前のときだけ残す (relatime)。
    Relative,
    /// 読むたびに残す (strictatime)。
    Always,
    /// 変えた時刻より古いものを読んだら、次にその時刻を見るか変えるか閉じるときに残す (macOS の APFS)。
    Deferred,
}

/// OS と置き場所ごとに違う意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// 確かめる順と断り方。
    pub manner: Manner,
    /// 名前の比べ方。
    pub names: Names,
    /// 名前の一区切りの長さの上限。
    pub name_max: usize,
    /// 名前の全体の長さの上限 (終わりの 0 を含まない)。
    pub path_max: usize,
    /// たどれるシンボリックリンクの数の上限。
    pub links_max: u32,
    /// シンボリックリンクの指す名前がこの長さを超えれば、内容と同じに置き場所を使う。
    pub link_inline: usize,
    /// パイプの入れ物の、確かめた大きさ。
    pub pipe: Capacity,
    /// ディレクトリの大きさ。
    pub directory_size: DirectorySize,
    /// ディレクトリのリンク数。
    pub directory_links: DirectoryLinks,
    /// 新しいもののグループ。
    pub new_group: NewGroup,
    /// 読んだ時刻の残し方。
    pub reading: Reading,
}

impl Rules {
    /// macOS 26 の、普通の APFS (名前の大文字と小文字を保ち、区別しない)。
    pub const MACOS: Rules = Rules {
        manner: Manner::Xnu,
        names: Names::FoldCase,
        name_max: 255,
        path_max: 1023,
        links_max: 32,
        link_inline: usize::MAX,
        pipe: Capacity::Known(512),
        directory_size: DirectorySize { empty: 64, each: 32 },
        directory_links: DirectoryLinks::Entries,
        new_group: NewGroup::OfDirectory,
        reading: Reading::Deferred,
    };

    /// Linux の tmpfs。パイプは 16 個のページ。
    pub const LINUX: Rules = Rules {
        manner: Manner::Linux,
        names: Names::Exact,
        name_max: 255,
        path_max: 4095,
        links_max: 40,
        link_inline: 127,
        pipe: Capacity::Pages(16),
        directory_size: DirectorySize { empty: 40, each: 20 },
        directory_links: DirectoryLinks::Directories,
        new_group: NewGroup::OfCreator,
        reading: Reading::Relative,
    };
}

/// プロセスの利用者とグループ (実効)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// 利用者の番号。
    pub user: u32,
    /// グループの番号。
    pub group: u32,
}

/// 始めるときのプロセスと置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// プロセスの番号。
    pub process: Process,
    /// プロセスの利用者とグループ。
    pub identity: Identity,
    /// 根のディレクトリの持ち主とグループ。
    pub root: Identity,
    /// 根のディレクトリの権限。
    pub mode: u16,
    /// 作るものから外す権限 (umask)。
    pub mask: u16,
    /// 記述子の数の上限。
    pub descriptors: i32,
    /// 始めた時刻。
    pub now: Time,
}

/// 幾つかのプロセスの分け合うファイル。操作は、いつも今のプロセスのもの。内容は `S` が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files<S> {
    rules: Rules,
    /// 今のプロセスのもの。
    own: Own,
    /// 今でないプロセスのもの。
    others: BTreeMap<Process, (Own, Descriptors)>,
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
        Files { rules, own: Own { identity: start.identity, mask: start.mask }, others: BTreeMap::new(), tree, table: Table::new(start.descriptors), store: Kept::new(store) }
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

    /// 内部の表が互いに合っているかを確かめる。
    ///
    /// # 契約
    /// - 拒む: 合わない所があれば `Failure::Broken`
    /// - 後: 名前の数、使われている数、親、木のつながり、記述子の数が全て合っている @test(every_case_answers_as_macos_did)
    pub fn audit(&self) -> Answer<()> {
        let mut descriptors = Vec::new();
        let mut holds = self.tree.places();
        for (_, parked) in self.others.values() {
            descriptors.push(parked);
        }
        holds.extend(self.table.audit(&descriptors)?);
        holds.extend(self.tree.running());
        holds.extend(self.tree.named_openings());
        holds.extend(self.tree.mapped_holds());
        holds.extend(self.store.watched());
        self.tree.audit(&holds)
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
