//! ディレクトリの木: 名前をたどる、つなぐ、外す、使われなくなったものを放す。

mod lookup;
mod change;
mod report;
pub(crate) mod mounts;
mod mounting;
pub use mounting::Temporary;
mod binding;
pub(crate) mod volumes;
pub(crate) mod spot;
mod pivot;
pub use binding::Recursion;
use self::mounts::Spot;

mod node;

pub(crate) use self::notices::Reached;
pub(crate) use self::rights::{granted, overrides};
pub(crate) use self::node::{Body, End, Found, Held, Last, Magic, Node, Origin};
use sake_num::len64;
use sake_ordered::BTreeMap;

use crate::{Answer, Case, Failure, Identity, Refusal};
use crate::directory::Directory;
use crate::name::Name;
use crate::namespace::Namespace;
use crate::notice::Notice;
use crate::processes::{Own, Process};
use crate::program::Program;
use crate::shown::{Device, Kind};
use crate::store::{ContentId, PAGE};
use crate::times::{Time, Times, Touch};

mod names;
mod unnamed;
mod descriptors;
mod mapped;
mod programs;
mod rights;
mod root;
mod told;
mod namespaces;
mod notices;
mod stamps;
mod threads;

pub(crate) use descriptors::Listing;
pub use told::{Fixed, IdFile, Identifier, Ipc, IpcLimit, MountList, Told};

/// 読む権限。
pub(crate) const READ: u16 = 4;
/// 書く権限。
pub(crate) const WRITE: u16 = 2;
/// 実行する権限。ディレクトリでは、名前をたどる権限。
pub(crate) const SEARCH: u16 = 1;
/// 始めの三つの権限の全て。
pub(crate) const RIGHTS: u16 = 0o777;
/// 実行すると持ち主になる印 (set-user-ID)。
pub(crate) const SET_USER: u16 = 0o4000;
/// 実行するとグループに入る印 (set-group-ID)。
pub(crate) const SET_GROUP: u16 = 0o2000;
/// ディレクトリの中の、自分のものだけを消せる印。
pub(crate) const STICKY: u16 = 0o1000;
/// グループの実行する権限。
pub(crate) const GROUP_RUN: u16 = 0o010;

/// 誰でもたどって読め、持ち主だけが書けるディレクトリの権限。
pub(crate) const OPEN_DIRECTORY: u16 = 0o755;
/// 長いシンボリックリンクの名前を置く所の大きさ。
const LINK_PAGE: u64 = PAGE;

/// 木の中の一つのもの (inode) の番号。二度と使い回さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NodeId(u64);

/// `/proc/<番号>` のリンク数 (Linux の固定の値)。
const PROCESS_LINKS: u64 = 9;
/// `/proc/<番号>/task/<番号>` のリンク数 (Linux の固定の値)。
const THREAD_LINKS: u64 = 7;

impl NodeId {
    /// 内容の置き場所での番号。
    pub(crate) const fn content(self) -> ContentId {
        ContentId::new(self.0)
    }

    /// inode の番号。
    pub(crate) const fn get(self) -> u64 {
        self.0
    }
}

/// ディレクトリの木。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tree {
    nodes: BTreeMap<NodeId, Node>,
    next: u64,
    /// 今の時刻。
    now: Time,
    /// 今のプロセス。
    process: Process,
    /// プロセスの今のディレクトリ。
    places: BTreeMap<Process, Spot>,
    /// `chroot` したプロセスの根。無いプロセスの根は [`Tree::ROOT`]。
    roots: BTreeMap<Process, Spot>,
    /// プロセスの動かしているプログラム。
    programs: BTreeMap<Process, Program>,
    /// `/proc` に見せないが、居ないとも答えないプロセス。
    unseen: Vec<Process>,
    /// `fd` のディレクトリと、その持ち主のプロセス。プロセスのものと、スレッドのもの。
    descriptor_directories: BTreeMap<NodeId, Process>,
    /// 長でないスレッドの番号と、そのプロセス。`/proc` の下にはディレクトリがあるが、並ばない。
    threads: BTreeMap<u32, Process>,
    /// 中身が他のディレクトリのものであるディレクトリと、その先 (`/proc/<スレッド>/task`)。
    aliases: BTreeMap<NodeId, NodeId>,
    /// 今のスレッドの番号。`/proc/thread-self` が指す。
    thread: u32,
    /// 権限の列によらず、他の利用者が開けないもの。
    guarded: Vec<NodeId>,
    /// 開いたものを引いた名前。名前の付け外しを追う。
    openings: BTreeMap<u64, Program>,
    /// `fd` のディレクトリを作ったときの、記述子の表の変更の数。
    settled: Option<u64>,
    /// 残している知らせ。見張る者が居なければ残さない。
    notices: Option<Vec<Notice>>,
    /// 前の付け替えの番号。
    cookie: u32,
    /// 名前空間の節。名前を持たず、木が使い続ける。
    namespaces: BTreeMap<Namespace, NodeId>,
    /// 繋いだ所。
    pub(crate) mounts: mounts::Mounts,
    /// 起動のときからある別の置き場所。作った順。
    volumes: Vec<volumes::Volume>,
}

impl Tree {
    /// 根のディレクトリ。
    pub(crate) const ROOT: NodeId = NodeId(0);

    /// 空の根のディレクトリだけの木。
    pub(crate) fn new(owner: Identity, mode: u16, now: Time, process: Process) -> Tree {
        let body = Body::Directory(Box::new(Directory::new(Tree::ROOT)));
        let root = Node { body, mode, owner, names: 1, times: Times::new(now), holds: 1, adoptable: false, origin: Origin::User, unnoted: false, attributes: BTreeMap::new() };
        Tree { nodes: BTreeMap::from([(Tree::ROOT, root)]), next: 1, now, process, places: BTreeMap::from([(process, Spot::ROOT)]), roots: BTreeMap::new(), programs: BTreeMap::new(), unseen: Vec::new(), descriptor_directories: BTreeMap::new(), threads: BTreeMap::new(), aliases: BTreeMap::new(), thread: process.0, guarded: Vec::new(), openings: BTreeMap::new(), settled: None, notices: None, cookie: 0, namespaces: BTreeMap::new(), mounts: mounts::Mounts::new(mounts::Attached { id: mounts::MountId::BUILT, point: mounts::Point::Top, root: Tree::ROOT, source: Box::default(), flags: mounts::MountFlags::default(), locked: false, pinned: mounts::MountFlags::default() }), volumes: Vec::new() }
    }

    /// 番号のもの。
    pub(crate) fn node(&self, id: NodeId) -> Answer<&Node> {
        self.nodes.get(&id).ok_or(Failure::Broken("番号のものが木に無い"))
    }

    /// 番号のものがまだ在るか。
    pub(crate) fn has(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// 番号のものを変えるために借りる。
    /// 番号のものの時刻を `touch` の通りにする (ホストが置く時。権限は確かめず、知らせない)。
    pub(crate) fn set_times(&mut self, id: NodeId, touch: Touch) -> Answer<()> {
        let now = self.now();
        self.node_mut(id)?.times.touch(touch, now);
        Ok(())
    }

    fn node_mut(&mut self, id: NodeId) -> Answer<&mut Node> {
        self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))
    }

    /// 番号のディレクトリの中身。中身を借りるディレクトリは、借りる先のもの。
    pub(crate) fn directory(&self, id: NodeId) -> Answer<&Directory> {
        self.own_directory(match self.aliases.get(&id) {
            Some(&real) => real,
            None => id,
        })
    }

    /// 番号のディレクトリそのもの。
    fn own_directory(&self, id: NodeId) -> Answer<&Directory> {
        match &self.node(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => Err(Refusal::NotDirectory.into()),
        }
    }

    /// 番号のディレクトリの中身を変えるために借りる。
    pub(crate) fn directory_mut(&mut self, id: NodeId) -> Answer<&mut Directory> {
        match &mut self.node_mut(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => Err(Refusal::NotDirectory.into()),
        }
    }

    /// 持っているものの数。
    pub(crate) fn count(&self) -> u64 {
        len64(self.nodes.len())
    }

    /// ディレクトリか。
    pub(crate) fn is_directory(&self, id: NodeId) -> Answer<bool> {
        Ok(matches!(self.node(id)?.body, Body::Directory(_)))
    }

    /// ものの種類。
    pub(crate) fn kind(&self, id: NodeId) -> Answer<Kind> {
        Ok(match self.node(id)?.body {
            Body::File | Body::Told(..) | Body::Namespace(_) => Kind::File,
            Body::Directory(_) => Kind::Directory,
            Body::Link(_) | Body::Magic(_) => Kind::Link,
            Body::Device(device) => Kind::Device(device),
            Body::Fifo => Kind::Fifo,
            Body::Socket => Kind::Socket,
        })
    }

    /// 名前を失ったか (使われているので残っているもの)。
    pub(crate) fn is_nameless(&self, id: NodeId) -> Answer<bool> {
        Ok(self.node(id)?.names == 0)
    }

    /// `who` が `want` の全てをしてよいか。
    pub(crate) fn permit(&self, id: NodeId, caller: Own, want: u16) -> Answer<()> {
        let who = caller.identity;
        if who.user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        if self.guarded.contains(&id) {
            return Err(Refusal::Denied.into());
        }
        let node = self.node(id)?;
        // (名前空間は書き換えられない印を持ち、権限より先に断る)
        if want & WRITE != 0 && matches!(node.body, Body::Namespace(_)) {
            return Err(Refusal::NotPermitted.into());
        }
        if granted(node.mode, node.owner, who) & want == want {
            return Ok(());
        }
        let directory = matches!(node.body, Body::Directory(_));
        if caller.overridden == Some(node.owner) && overrides(directory, node.mode, want) { Ok(()) } else { Err(Refusal::Denied.into()) }
    }

}

/// 新しいものの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NewBody {
    /// 空のファイル。
    File,
    /// 空のディレクトリ。
    Directory,
    /// シンボリックリンクと、その指す名前。
    Link(Box<[u8]>),
    /// 指す先が、動いているプロセスで決まるリンク。
    Magic(Magic),
    /// 文字の装置。
    Device(Device),
    /// OS の層の様子を書いた `/proc` のファイル。
    Told(Told),
    /// 名前つきパイプ。
    Fifo,
    /// ソケットの節。
    Socket,
}

/// 放したもの。
enum Collected {
    /// まだ使われているか、後の始末が要らないもの。
    Nothing,
    /// ファイル。内容を捨てる。
    File,
    /// ディレクトリ。`..` を使い終える。
    Directory { parent: NodeId },
}

/// 数えを一つ増やす。
#[flux_rs::spec(fn(&mut BTreeMap<NodeId, u64>, NodeId))]
fn count(counts: &mut BTreeMap<NodeId, u64>, id: NodeId) {
    let count = counts.entry(id).or_default();
    *count = count.saturating_add(1);
}

/// 最後の区切りの名前。`.` と `..` なら `dots` で断る。
pub(crate) fn named(last: Last, dots: Refusal) -> Answer<Name> {
    match last {
        Last::Named(name) => Ok(name),
        Last::Here | Last::Up => Err(dots.into()),
        Last::Root => Err(Failure::Unmeasured(Case::Root)),
        Last::Long(refusal) => Err(refusal.into()),
        // (探すときは、呼ぶ前に無い名前として断っている。ここに来るのは作る名前)
        Last::Unusable => Err(Refusal::IllegalSequence.into()),
        Last::Program(_) | Last::Opened(_) => Err(Failure::Unmeasured(Case::Processes)),
    }
}
