//! ディレクトリの木: 名前をたどる、つなぐ、外す、使われなくなったものを放す。

mod lookup;
mod change;
mod report;

mod node;

pub(crate) use self::node::{Body, End, Found, Held, Last, Magic, Node, Origin};
use sake_num::len64;
use sake_ordered::BTreeMap;

use crate::{Answer, Case, Failure, Identity, Reading, Refusal};
use crate::directory::Directory;
use crate::name::Name;
use crate::processes::Process;
use crate::program::Program;
use crate::shown::{Device, Kind};
use crate::store::PAGE;
use crate::times::{Time, Times, Touch};

mod names;
mod descriptors;
mod mapped;
mod programs;
mod told;

pub use told::{Fixed, MountList, Told};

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

impl NodeId {
    /// 内容の置き場所での番号。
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
    places: BTreeMap<Process, NodeId>,
    /// プロセスの動かしているプログラム。
    programs: BTreeMap<Process, Program>,
    /// `/proc` に見せないが、居ないとも答えないプロセス。
    unseen: Vec<Process>,
    /// プロセスの `fd` のディレクトリ。
    descriptor_directories: BTreeMap<Process, NodeId>,
    /// 開いたものを引いた名前。名前の付け外しを追う。
    openings: BTreeMap<u64, Program>,
    /// メモリへ写したファイルを引いた名前。番号は並びの位置。名前の付け外しを追い、写したファイルは消えない。
    mapped: Vec<Program>,
    /// 写したファイルの、内容を変えた回数。
    changes: BTreeMap<NodeId, u64>,
    /// `fd` のディレクトリを作ったときの、記述子の表の変更の数。
    settled: Option<u64>,
}

impl Tree {
    /// 根のディレクトリ。
    pub(crate) const ROOT: NodeId = NodeId(0);

    /// 空の根のディレクトリだけの木。
    pub(crate) fn new(owner: Identity, mode: u16, now: Time, process: Process) -> Tree {
        let body = Body::Directory(Box::new(Directory::new(Tree::ROOT)));
        let root = Node { body, mode, owner, names: 1, times: Times::new(now), holds: 0, origin: Origin::User, unnoted: false, attributes: BTreeMap::new() };
        Tree { nodes: BTreeMap::from([(Tree::ROOT, root)]), next: 1, now, process, places: BTreeMap::from([(process, Tree::ROOT)]), programs: BTreeMap::new(), unseen: Vec::new(), descriptor_directories: BTreeMap::new(), openings: BTreeMap::new(), mapped: Vec::new(), changes: BTreeMap::new(), settled: None }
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
    fn node_mut(&mut self, id: NodeId) -> Answer<&mut Node> {
        self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))
    }

    /// この後の操作の時刻を決める。
    pub(crate) const fn set_now(&mut self, now: Time) {
        self.now = now;
    }

    /// 今の時刻。
    pub(crate) const fn now(&self) -> Time {
        self.now
    }

    /// 読んだことを残す。
    pub(crate) fn accessed(&mut self, id: NodeId, reading: Reading) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        match reading {
            Reading::Deferred => node.unnoted |= Times::stored(node.times.accessed) < Times::stored(node.times.modified),
            Reading::Relative | Reading::Always => node.times.note_read(now, reading),
        }
        Ok(())
    }

    /// ものの時刻。
    pub(crate) fn times(&self, id: NodeId) -> Answer<Times> {
        Ok(self.node(id)?.times)
    }

    /// 残していない読んだ時刻を、今の時刻で残す。
    pub(crate) fn look(&mut self, id: NodeId) -> Answer<()> {
        let now = self.now;
        let node = self.node_mut(id)?;
        if std::mem::take(&mut node.unnoted) {
            node.times.accessed = now;
        }
        Ok(())
    }

    /// 内容を変えたことを残す。
    pub(crate) fn written(&mut self, id: NodeId) -> Answer<()> {
        self.look(id)?;
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.times.note_write(now);
        if let Some(count) = self.changes.get_mut(&id) {
            *count = count.wrapping_add(1);
        }
        Ok(())
    }

    /// 状態を変えたことを残す。
    fn altered(&mut self, id: NodeId) -> Answer<()> {
        self.look(id)?;
        let now = self.now;
        self.node_mut(id)?.times.changed = now;
        Ok(())
    }

    /// 時刻を頼まれた値にする。
    pub(crate) fn touch(&mut self, id: NodeId, touch: Touch, reading: Reading) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.unnoted = false;
        node.times.touch(touch, now);
        // (macOS は、作る前に変えたことになるものを、その時に作ったことにする)
        if reading == Reading::Deferred && Times::stored(node.times.modified) < Times::stored(node.times.born) {
            node.times.born = node.times.modified;
        }
        Ok(())
    }

    /// 番号のディレクトリの中身。
    pub(crate) fn directory(&self, id: NodeId) -> Answer<&Directory> {
        match &self.node(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => Err(Refusal::NotDirectory.into()),
        }
    }

    /// 番号のディレクトリの中身を変えるために借りる。
    pub(crate) fn directory_mut(&mut self, id: NodeId) -> Answer<&mut Directory> {
        match &mut self.node_mut(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => Err(Refusal::NotDirectory.into()),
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
            Body::File | Body::Told(..) => Kind::File,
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
    pub(crate) fn permit(&self, id: NodeId, who: Identity, want: u16) -> Answer<()> {
        if who.user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        let node = self.node(id)?;
        if granted(node.mode, node.owner, who) & want == want { Ok(()) } else { Err(Refusal::Denied.into()) }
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
        Last::Program(_) | Last::Opened(_) => Err(Failure::Unmeasured(Case::Processes)),
    }
}

/// 権限 `mode` と持ち主 `owner` のものに `who` のできること。
///
/// # 契約
/// - 後: 持ち主、グループ、残りのうち、初めに当てはまる三ビット @kani(the_first_class_that_fits_decides)
pub(crate) const fn granted(mode: u16, owner: Identity, who: Identity) -> u16 {
    let class = if owner.user == who.user {
        mode >> 6
    } else if owner.group == who.group {
        mode >> 3
    } else {
        mode
    };
    class & 7
}
