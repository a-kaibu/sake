//! ディレクトリの木: 名前をたどる、つなぐ、外す、使われなくなったものを放す。

use sake_num::{Absent, OrAbsent as _};
use std::borrow::Cow;
use sake_ordered::BTreeMap;

mod names;
mod descriptors;
mod mapped;
mod programs;

use sake_num::len64;

use crate::directory::Directory;
use crate::name::{Name, Part, Step, parts};
use crate::processes::Process;
use crate::program::Program;
use crate::shown::{Device, Kind, Stat};
use crate::store::PAGE;
use crate::times::{Time, Times, Touch};
use crate::descriptors::Unnamed;
use crate::{Answer, Case, DirectoryLinks, Failure, Identity, Manner, NewGroup, Reading, Refusal, Rules};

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

/// `/proc` の、OS の層が内容を作るファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// プロセスのメモリの対応の並び (`/proc/<番号>/maps`)。
    Maps(Process),
    /// プロセスの引数の並び (`/proc/<番号>/cmdline`)。読むたびに今のメモリから作る。
    Arguments(Process),
    /// プロセスの名前 (`/proc/<番号>/comm`)。先頭から読むときに作る。そのプロセス自身が書くと名前が替わる。
    Name(Process),
    /// プロセスの環境の並び (`/proc/<番号>/environ`)。引数の並びと同じく、読むたびに今のメモリから作る。
    Environment(Process),
    /// プロセスの様子の一行 (`/proc/<番号>/stat`)。先頭から読むときに作り、続きはその写しを読む。
    Status(Process),
    /// プロセスの様子の欄の並び (`/proc/<番号>/status`)。`stat` と同じく、先頭から読むときに作る。
    Report(Process),
    /// プロセスに繋がっている所の並び (`/proc/<番号>/mounts`)。`stat` と同じく、先頭から読むときに作る。
    Mounts(Process),
    /// CPU の様子 (`/proc/cpuinfo`)。同じく先頭から読むときに作る。
    Processors,
    /// 主記憶の様子 (`/proc/meminfo`)。同じく先頭から読むときに作る。
    Memory,
    /// 起動からの時間 (`/proc/uptime`)。同じく先頭から読むときに作る。
    Uptime,
    /// 負荷の平均 (`/proc/loadavg`)。同じく先頭から読むときに作る。
    Load,
    /// CPU の時間と数え上げ (`/proc/stat`)。同じく先頭から読むときに作る。
    Statistics,
    /// AF_UNIX のソケットの並び (`/proc/<番号>/net/unix`)。先頭から読むときに作る。
    LocalSockets,
    /// 動いている間は変わらないもの。
    Fixed(Fixed),
}

/// `/proc` の、内容の変わらないファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    /// TCP のソケットの並び (`/proc/<番号>/net/tcp`)。
    Tcp,
    /// UDP のソケットの並び (`/proc/<番号>/net/udp`)。
    Udp,
    /// 生の IP のソケットの並び (`/proc/<番号>/net/raw`)。
    Raw,
    /// 読み込んだモジュールの並び (`/proc/modules`)。
    Modules,
    /// カーネルの版 (`/proc/version`)。
    Version,
    /// 使えるファイルシステムの並び (`/proc/filesystems`)。
    Filesystems,
    /// カーネルの汚れの印 (`/proc/sys/kernel/tainted`)。
    Tainted,
    /// カーネルの記録を特権の利用者だけが読む設定 (`/proc/sys/kernel/dmesg_restrict`)。
    LogRestriction,
    /// 機械の名前 (`/proc/sys/kernel/hostname`)。
    NodeName,
    /// 領域の名前 (`/proc/sys/kernel/domainname`)。
    DomainName,
    /// OS の名前 (`/proc/sys/kernel/ostype`)。
    SystemName,
    /// カーネルの版の番号 (`/proc/sys/kernel/osrelease`)。
    Release,
    /// 一つのプロセスの持てる補助のグループの数 (`/proc/sys/kernel/ngroups_max`)。
    GroupLimit,
    /// カーネルを組み立てた版 (`/proc/sys/kernel/version`)。
    Build,
    /// ブロック装置の区画の並び (`/proc/partitions`)。
    Partitions,
    /// 口ごとの通信の数え上げ (`/proc/<番号>/net/dev`)。
    Devices,
    /// IPv4 の経路の並び (`/proc/<番号>/net/route`)。
    Routes,
}

/// ものの中身。ファイルの内容は置き場所が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory(Box<Directory>),
    /// シンボリックリンクと、その指す名前。
    Link(Box<[u8]>),
    /// 指す先が、動いているプロセスで決まるリンク。
    Magic(Magic),
    /// 文字の装置。
    Device(Device),
    /// 名前つきパイプ。内容は開いている間だけ、開いたものの表が持つ。
    Fifo,
    /// ソケットの節。開くことはできない。
    Socket,
    /// OS の層の様子を書いた `/proc` のファイル。内容は持たず、読むときに OS の層が作る。
    Told(Told),
}

/// 動いているプロセスで指す先の決まるリンク。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Magic {
    /// 今のプロセスの番号 (`/proc/self`)。
    Current,
    /// プロセスの動かしているプログラム (`/proc/<番号>/exe`)。名前を通らずに、ファイルそのものを指す。
    Program(Process),
    /// プロセスの今のディレクトリ (`/proc/<番号>/cwd`)。名前を通らずに、ディレクトリそのものを指す。
    Place(Process),
    /// プロセスの根のディレクトリ (`/proc/<番号>/root`)。どのプロセスも木の根。
    Root,
    /// 記述子の開いた先 (`/proc/<番号>/fd/<記述子>`)。名前を通らずに、開いた先そのものを指す。
    Descriptor(Held),
}

/// 記述子の開いた先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// 木の中のもの。
    Node {
        /// 指すもの。
        node: NodeId,
        /// 開いたもの (引いた名前を覚えている)。
        description: u64,
    },
    /// 名前の無いもの。
    Unnamed(Unnamed),
}

/// ものを作った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// プログラム。
    User,
    /// カーネルが装置を見せるために作ったディレクトリ (`/dev`)。知っている名前だけがあり、大きさと時刻は持たない。
    Devices,
    /// カーネルがプロセスを見せるために作ったもの (`/proc` の下)。知っている名前だけがある。
    Processes,
    /// カーネルが設定を見せるために作ったもの (`/proc/sys` の下)。知っている名前だけがあり、ディレクトリのリンク数は 1。
    Settings,
    /// プロセスの記述子のディレクトリ (`/proc/<番号>/fd`)。在る記述子の番号だけがある。
    Descriptors(Process),
}

/// 木の中の一つのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) body: Body,
    pub(crate) mode: u16,
    pub(crate) owner: Identity,
    /// 指す名前の数。ディレクトリは 1 で、消すと 0。
    names: u64,
    times: Times,
    /// 使っているものの数: 開いたもの、今のディレクトリ、中のディレクトリの `..`、動いているプログラム。
    holds: u64,
    /// 作った者。
    pub(crate) origin: Origin,
    /// 読んだ時刻をまだ残していない (macOS)。
    unnoted: bool,
    /// 拡張属性。名前と値。
    pub(crate) attributes: BTreeMap<Box<[u8]>, Box<[u8]>>,
}

/// たどった名前の最後の区切り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Last {
    /// 普通の名前。
    Named(Name),
    /// `.`。
    Here,
    /// `..`。
    Up,
    /// 根のディレクトリそのもの (`/`)。
    Root,
    /// 長すぎる名前と、それを探したときの理由 ([`End::Parent`] だけ)。
    Long(Refusal),
    /// 動いているプログラムを指すリンクと、そのプログラム。
    Program(Program),
    /// 記述子の開いた先を指すリンクと、開いたときに引いた名前。
    Opened(Program),
}

/// 名前の最後の区切りの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// シンボリックリンクならたどる。
    Follow,
    /// シンボリックリンクは、後ろに `/` があるときだけたどる。
    Keep,
    /// たどらず、後ろの `/` は呼ぶ側が見る。
    Parent,
    /// ファイルを作るためにたどる。後ろに `/` があれば断る。
    Create,
    /// 在れば断るファイルを作る。たどらず、後ろに `/` があれば断る。
    New,
}

/// 名前の導いた所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// 最後の区切りを探したディレクトリ。
    pub(crate) parent: NodeId,
    /// 最後の区切り。
    pub(crate) last: Last,
    /// その指すもの。
    pub(crate) node: Option<NodeId>,
    /// 名前が `/` で終わったか。
    pub(crate) slash: bool,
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
        Tree { nodes: BTreeMap::from([(Tree::ROOT, root)]), next: 1, now, process, places: BTreeMap::from([(process, Tree::ROOT)]), programs: BTreeMap::new(), unseen: Vec::new(), descriptor_directories: BTreeMap::new(), openings: BTreeMap::new(), mapped: Vec::new(), settled: None }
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

    /// `start` から名前をたどる。最後の区切りは `end` の通りに扱う。
    #[flux_rs::spec(fn(&mut Self, &Rules, Identity, NodeId, &[u8], End) -> Result<Found, Failure>)]
    pub(crate) fn find(&mut self, rules: &Rules, who: Identity, start: NodeId, path: &[u8], end: End) -> Answer<Found> {
        let mut rest = parts(rules, path)?;
        let mut at = if path.starts_with(b"/") { Tree::ROOT } else { start };
        let mut links = 0_u32;
        while let Some(Step { part, slash }) = rest.pop() {
            let is_last = rest.is_empty();
            let directory = self.directory(at)?;
            self.permit(at, who, SEARCH)?;
            let (last, node) = match part {
                Part::Here => (Last::Here, Some(at)),
                Part::Up => (Last::Up, Some(directory.parent)),
                Part::Named(name) => {
                    let node = directory.entry(&name);
                    // (`/proc` の居ないプロセスの番号は、たどると無い)
                    let looked_up = !is_last || matches!(end, End::Follow | End::Keep);
                    if node.is_none() && looked_up && self.names_nobody(at, name.bytes())? {
                        return Err(Refusal::NoEntry.into());
                    }
                    // (`/proc` の知らない名前と、`/proc` の中の名前そのものへの操作)
                    if node.is_none() || (is_last && end == End::Parent) {
                        self.plain(at)?;
                    }
                    (Last::Named(name), node)
                }
                Part::Long => {
                    let refusal = if self.node(at)?.names == 0 { Refusal::NoEntry } else { Refusal::TooLong };
                    match end {
                        End::Parent if is_last => (Last::Long(refusal), None),
                        End::Create | End::New if is_last && slash && refusal == Refusal::TooLong => return Err(Refusal::IsDirectory.into()),
                        End::Parent | End::Create | End::New | End::Follow | End::Keep => return Err(refusal.into()),
                    }
                }
            };
            if is_last && slash && matches!(end, End::Create | End::New) && matches!(last, Last::Named(_)) {
                return Err(Refusal::IsDirectory.into());
            }
            let Some(id) = node else {
                return if is_last { Ok(Found { parent: at, last, node: None, slash }) } else { Err(Refusal::NoEntry.into()) };
            };
            let follows = !is_last || match end {
                End::Follow | End::Create => true,
                End::Keep => slash,
                End::Parent | End::New => false,
            };
            let target = if follows {
                match &self.node(id)?.body {
                    Body::Link(to) => Some(Cow::Borrowed(to.as_ref())),
                    Body::Magic(Magic::Current) => Some(Cow::Owned(self.process.name())),
                    Body::Magic(Magic::Program(process)) => {
                        let program = self.program(*process)?.clone();
                        // (指すのは、いつも普通のファイル)
                        return if is_last && !slash { Ok(Found { parent: program.parent, node: Some(program.node), last: Last::Program(program), slash }) } else { Err(Refusal::NotDirectory.into()) };
                    }
                    Body::Magic(Magic::Root) => Some(Cow::Borrowed(b"/".as_slice())),
                    Body::Magic(Magic::Descriptor(Held::Unnamed(what))) => {
                        return if is_last && !slash { Err(Failure::Unnamed(*what)) } else { Err(Refusal::NotDirectory.into()) };
                    }
                    Body::Magic(Magic::Descriptor(Held::Node { node, description })) => {
                        let (node, description) = (*node, *description);
                        if self.is_directory(node)? {
                            if is_last {
                                return Ok(Found { parent: self.directory(node)?.parent, node: Some(node), last: Last::Here, slash });
                            }
                            at = node;
                            continue;
                        }
                        if !is_last || slash {
                            return Err(Refusal::NotDirectory.into());
                        }
                        let reference = self.opening(description).cloned().ok_or(Failure::Broken("開いたものを引いた名前が無い"))?;
                        return Ok(Found { parent: reference.parent, node: Some(node), last: Last::Opened(reference), slash });
                    }
                    Body::Magic(Magic::Place(process)) => {
                        let place = self.place(*process)?;
                        if is_last {
                            return Ok(Found { parent: self.directory(place)?.parent, node: Some(place), last: Last::Here, slash });
                        }
                        at = place;
                        continue;
                    }
                    Body::File | Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => None,
                }
            } else {
                None
            };
            if let Some(to) = target {
                links = links.saturating_add(1);
                if links > rules.links_max {
                    return Err(Refusal::TooManyLinks.into());
                }
                let mut target = parts(rules, &to)?;
                if let Some(end) = target.first_mut() {
                    end.slash |= slash;
                }
                rest.append(&mut target);
                if to.starts_with(b"/") {
                    at = Tree::ROOT;
                }
                // (Linux は、たどれなくても、通ったリンクを読んだことにする)
                if rules.manner == Manner::Linux {
                    self.accessed(id, rules.reading)?;
                }
                continue;
            }
            if is_last {
                if slash && end != End::Parent && !self.is_directory(id)? {
                    return Err(Refusal::NotDirectory.into());
                }
                return Ok(Found { parent: at, last, node: Some(id), slash });
            }
            at = id;
        }
        // (`/` だけの名前か、根を指すリンク)
        Ok(Found { parent: at, last: Last::Root, node: Some(at), slash: true })
    }

    /// 名前の導いた、何も無い所に新しいものを置く。
    #[flux_rs::spec(fn(&mut Self, &Rules, Identity, Found, NewBody, u16) -> Result<NodeId, Failure>)]
    pub(crate) fn create(&mut self, rules: &Rules, who: Identity, at: Found, body: NewBody, mode: u16) -> Answer<NodeId> {
        let name = named(at.last, Refusal::Exists)?;
        let parent = self.node(at.parent)?;
        if parent.names == 0 {
            return Err(Refusal::NoEntry.into());
        }
        let (group, mode) = match rules.new_group {
            NewGroup::OfDirectory => (parent.owner.group, mode),
            NewGroup::OfCreator if parent.mode & SET_GROUP == 0 => (who.group, mode),
            NewGroup::OfCreator => (parent.owner.group, match body {
                NewBody::Directory => mode | SET_GROUP,
                NewBody::File if mode & (SET_GROUP | GROUP_RUN) == SET_GROUP | GROUP_RUN && parent.owner.group != who.group => mode & !SET_GROUP,
                NewBody::File | NewBody::Link(_) | NewBody::Magic(_) | NewBody::Device(_) | NewBody::Fifo | NewBody::Socket | NewBody::Told(..) => mode,
            }),
        };
        self.permit(at.parent, who, WRITE)?;
        self.add((at.parent, name), body, Identity { user: who.user, group }, mode)
    }

    /// ディレクトリの空いている名前に、新しいものを置く。
    #[flux_rs::spec(fn(&mut Self, (NodeId, Name), NewBody, Identity, u16) -> Result<NodeId, Failure>)]
    fn add(&mut self, at: (NodeId, Name), body: NewBody, owner: Identity, mode: u16) -> Answer<NodeId> {
        let (at, name) = at;
        let id = NodeId(self.next);
        self.next = self.next.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        let inner = u64::from(matches!(body, NewBody::Directory));
        let body = match body {
            NewBody::File => Body::File,
            NewBody::Link(to) => Body::Link(to),
            NewBody::Magic(magic) => Body::Magic(magic),
            NewBody::Device(device) => Body::Device(device),
            NewBody::Fifo => Body::Fifo,
            NewBody::Socket => Body::Socket,
            NewBody::Told(told) => Body::Told(told),
            NewBody::Directory => {
                self.hold(at);
                Body::Directory(Box::new(Directory::new(at)))
            }
        };
        self.nodes.insert(id, Node { body, mode, owner, names: 1, times: Times::new(self.now), holds: 0, origin: Origin::User, unnoted: false, attributes: BTreeMap::new() });
        self.written(at)?;
        let parent = self.directory_mut(at)?;
        parent.insert(name, id, None);
        parent.directories = parent.directories.saturating_add(inner);
        Ok(id)
    }

    /// もう一つの名前を付けられるか。
    pub(crate) fn linkable(&self, id: NodeId) -> Answer<()> {
        self.plain(id)?;
        if self.is_directory(id)? { Err(Refusal::NotPermitted.into()) } else { Ok(()) }
    }

    /// `parent` に新しい名前を入れてよいか (Linux の順)。
    pub(crate) fn enterable(&self, parent: NodeId, who: Identity) -> Answer<()> {
        if self.node(parent)?.names == 0 {
            return Err(Refusal::NoEntry.into());
        }
        self.permit(parent, who, WRITE)
    }

    /// `parent` の中の `id` の名前を外してよいか (Linux の順)。
    pub(crate) fn removable(&self, parent: NodeId, id: NodeId, who: Identity) -> Answer<()> {
        self.permit(parent, who, WRITE)?;
        let parent = self.node(parent)?;
        let own = who.user == parent.owner.user || who.user == self.node(id)?.owner.user;
        if parent.mode & STICKY != 0 && !own { Err(Refusal::NotPermitted.into()) } else { Ok(()) }
    }

    /// 使っている数を増やす。
    pub(crate) fn hold(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.holds = node.holds.saturating_add(1);
        }
    }

    /// 使い終える。名前も使っているものも無くなれば放し、ディレクトリなら `..` を使い終える。
    pub(crate) fn release(&mut self, id: NodeId) -> Answer<Option<NodeId>> {
        let mut at = id;
        loop {
            let node = self.node_mut(at)?;
            node.holds = node.holds.checked_sub(1).ok_or(Failure::Broken("使っていないものを使い終えた"))?;
            match self.collect(at)? {
                Collected::Directory { parent } => at = parent,
                Collected::File => return Ok(Some(at)),
                Collected::Nothing => return Ok(None),
            }
        }
    }

    /// 名前も使っているものも無ければ放す。
    fn collect(&mut self, id: NodeId) -> Answer<Collected> {
        let node = self.node(id)?;
        if node.names != 0 || node.holds != 0 {
            return Ok(Collected::Nothing);
        }
        let collected = match &node.body {
            Body::File => Collected::File,
            Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => Collected::Nothing,
            Body::Directory(directory) => Collected::Directory { parent: directory.parent },
        };
        self.nodes.remove(&id);
        Ok(collected)
    }

    /// 権限を変える。
    #[flux_rs::spec(fn(&mut Self, NodeId, u16) -> Result<(), Failure>)]
    pub(crate) fn set_mode(&mut self, id: NodeId, mode: u16) -> Answer<()> {
        self.node_mut(id)?.mode = mode;
        self.altered(id)
    }

    /// 属性 `name` を `value` にする。`None` なら除く。
    pub(crate) fn keep_attribute(&mut self, id: NodeId, name: &[u8], value: Option<&[u8]>) -> Answer<()> {
        let attributes = &mut self.node_mut(id)?.attributes;
        match value {
            Some(value) => attributes.insert(name.into(), value.into()),
            None => attributes.remove(name),
        };
        self.altered(id)
    }

    /// 持ち主とグループと権限を変える。
    pub(crate) fn set_owner(&mut self, id: NodeId, owner: Identity, mode: u16) -> Answer<()> {
        let node = self.node_mut(id)?;
        node.owner = owner;
        node.mode = mode;
        self.altered(id)
    }

    /// 内容を変える操作が、実行すると持ち主やグループになる印を外す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 権限は `mode`。時刻は、内容を変える操作が自分で残すので、変わらない @test(resizing_to_the_same_length_matches_linux)
    #[flux_rs::spec(fn(&mut Self, NodeId, u16) -> Result<(), Failure>)]
    pub(crate) fn strip(&mut self, id: NodeId, mode: u16) -> Answer<()> {
        self.node_mut(id)?.mode = mode;
        Ok(())
    }

    /// `stat` の示すもの。`content` は、ファイルならその内容の長さ、`held` はそれを置いている所の大きさ。
    pub(crate) fn stat(&self, rules: &Rules, id: NodeId, content: u64, held: u64) -> Answer<Stat> {
        let node = self.node(id)?;
        let shows_processes = match node.origin {
            Origin::User => false,
            Origin::Processes | Origin::Settings | Origin::Descriptors(_) => true,
            // (`/dev` のリンクは、指す名前だけを持つ。装置とディレクトリは、実機の番号や大きさに依る)
            Origin::Devices => match &node.body {
                Body::Link(to) => return Ok(Stat { number: id.0, kind: self.kind(id)?, mode: node.mode, links: node.names, owner: node.owner, size: len64(to.len()), held: 0, times: node.times, kernel: false }),
                Body::File | Body::Directory(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => return Err(Failure::Unmeasured(Case::Processes)),
            },
        };
        let (mut held, kind) = (held, self.kind(id)?);
        let (links, size) = match &node.body {
            Body::File | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => (node.names, content),
            Body::Link(to) => {
                if to.len() > rules.link_inline {
                    held = LINK_PAGE;
                }
                (node.names, len64(to.len()))
            }
            Body::Directory(directory) => {
                let entries = len64(directory.len());
                // (`/proc` の下のディレクトリは大きさを持たず、プロセスのディレクトリのリンク数は中身に依らない)
                if shows_processes {
                    let links = match node.origin {
                        Origin::Settings => 1,
                        Origin::Processes if directory.parent == Tree::ROOT => directory.directories.saturating_add(2),
                        Origin::Descriptors(_) => 2,
                        Origin::User | Origin::Devices | Origin::Processes => PROCESS_LINKS,
                    };
                    return Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size: 0, held: 0, times: node.times, kernel: true });
                }
                let links = match rules.directory_links {
                    DirectoryLinks::Entries => entries.saturating_add(2),
                    // (消されたディレクトリは、`.` の数も失う)
                    DirectoryLinks::Directories if node.names == 0 => 0,
                    DirectoryLinks::Directories => directory.directories.saturating_add(2),
                };
                (links, rules.directory_size.each.saturating_mul(entries).saturating_add(rules.directory_size.empty))
            }
        };
        Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size, held, times: node.times, kernel: shows_processes })
    }

    /// 木が、名前・使っているもの・`..` について合っているかを確かめる。`users` は木の外で使っているものの全て。
    pub(crate) fn audit(&self, users: &[NodeId]) -> Answer<()> {
        let mut names = BTreeMap::from([(Tree::ROOT, 1_u64)]);
        let mut holds: BTreeMap<NodeId, u64> = BTreeMap::new();
        for id in users {
            count(&mut holds, *id);
        }
        for (at, node) in &self.nodes {
            let Body::Directory(directory) = &node.body else { continue };
            let mut inner = 0_u64;
            for id in directory.nodes() {
                count(&mut names, id);
                inner = inner.saturating_add(u64::from(self.is_directory(id)?));
                if self.is_directory(id)? && self.parent(id)? != *at {
                    return Err(Failure::Broken("ディレクトリの親が、名前を持つ所と違う"));
                }
            }
            if inner != directory.directories {
                return Err(Failure::Broken("中のディレクトリの数"));
            }
            if *at != Tree::ROOT {
                count(&mut holds, directory.parent);
            }
            if node.names == 0 && !directory.is_empty() {
                return Err(Failure::Broken("消されたディレクトリに名前がある"));
            }
            if node.names != 0 && !self.within(*at, Tree::ROOT)? {
                return Err(Failure::Broken("ディレクトリが根の下に無い"));
            }
        }
        for (id, node) in &self.nodes {
            if names.get(id).copied().absent(Absent::NotFound, 0) != node.names {
                return Err(Failure::Broken("名前の数が合わない"));
            }
            if holds.get(id).copied().absent(Absent::NotFound, 0) != node.holds {
                return Err(Failure::Broken("使っている数が合わない"));
            }
            if node.names == 0 && node.holds == 0 {
                return Err(Failure::Broken("使われないものが残っている"));
            }
        }
        if names.keys().chain(holds.keys()).all(|id| self.nodes.contains_key(id)) { Ok(()) } else { Err(Failure::Broken("無いものを指している")) }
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
