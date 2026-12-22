//! ディレクトリの木: 名前をたどる、つなぐ、外す、使われなくなったものを放す。

use std::collections::BTreeMap;

use crate::name::{Name, Part, Step, parts};
use crate::{Answer, Case, DirectoryLinks, Failure, Identity, NewGroup, Refusal, Rules};

/// 読む権限。
pub(crate) const READ: u16 = 4;
/// 書く権限。
pub(crate) const WRITE: u16 = 2;
/// 実行する権限。ディレクトリでは、名前をたどる権限。
pub(crate) const SEARCH: u16 = 1;
/// 始めの三つの権限の全て。
pub(crate) const RIGHTS: u16 = 0o777;

/// 木の中の一つのもの (inode) の番号。二度と使い回さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NodeId(u64);

impl NodeId {
    /// 内容の置き場所での番号。
    ///
    /// # 契約
    /// - 後: 番号の値
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(Self) -> u64)]
    pub(crate) const fn get(self) -> u64 {
        self.0
    }
}

/// ものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory,
    /// シンボリックリンク。
    Link,
}

/// `stat` の示すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    /// 番号 (inode)。
    pub number: u64,
    /// 種類。
    pub kind: Kind,
    /// 権限。
    pub mode: u16,
    /// リンク数。
    pub links: u64,
    /// 持ち主。
    pub owner: Identity,
    /// 大きさ。
    pub size: u64,
}

/// 開いたものの示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// 木の中のもの。
    Node(Stat),
    /// パイプ。
    Pipe {
        /// 入っているバイト数。
        waiting: usize,
    },
    /// 外の口。番号は OS の層が付けたもの。
    Outside(u32),
}

/// ものの中身。ファイルの内容は置き場所が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory(Directory),
    /// シンボリックリンクと、その指す名前。
    Link(Box<[u8]>),
}

/// ディレクトリの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Directory {
    entries: BTreeMap<Name, NodeId>,
    /// `..` の指すディレクトリ。消された後も指し続ける。
    parent: NodeId,
}

impl Directory {
    /// 名前が一つも無いか。
    ///
    /// # 契約
    /// - 後: 中に名前が無ければ真
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 木の中の一つのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) body: Body,
    pub(crate) mode: u16,
    pub(crate) owner: Identity,
    /// 指す名前の数。ディレクトリは 1 で、消すと 0。
    names: u64,
    /// 使っているものの数: 開いたもの、今のディレクトリ、中のディレクトリの `..`。
    holds: u64,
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
}

impl Tree {
    /// 根のディレクトリ。
    pub(crate) const ROOT: NodeId = NodeId(0);

    /// 空の根のディレクトリだけの木。
    ///
    /// # 契約
    /// - 後: 根は空で、`..` は根そのもの
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(Identity, u16) -> Self)]
    pub(crate) fn new(owner: Identity, mode: u16) -> Tree {
        let body = Body::Directory(Directory { entries: BTreeMap::new(), parent: Tree::ROOT });
        let root = Node { body, mode, owner, names: 1, holds: 0 };
        Tree { nodes: BTreeMap::from([(Tree::ROOT, root)]), next: 1 }
    }

    /// 番号のもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 番号のもの
    pub(crate) fn node(&self, id: NodeId) -> Answer<&Node> {
        self.nodes.get(&id).ok_or(Failure::Broken("番号のものが木に無い"))
    }

    /// 番号のものがまだ在るか。
    ///
    /// # 契約
    /// - 後: 名前か使う者が残っていれば真
    pub(crate) fn has(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// 番号のものを変えるために借りる。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 番号のもの
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn node_mut(&mut self, id: NodeId) -> Answer<&mut Node> {
        self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))
    }

    /// 番号のディレクトリの中身。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: ディレクトリの中身
    pub(crate) fn directory(&self, id: NodeId) -> Answer<&Directory> {
        match &self.node(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) => Err(Refusal::NotDirectory.into()),
        }
    }

    /// 番号のディレクトリの中身を変えるために借りる。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: ディレクトリの中身
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn directory_mut(&mut self, id: NodeId) -> Answer<&mut Directory> {
        match &mut self.node_mut(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) => Err(Refusal::NotDirectory.into()),
        }
    }

    /// ディレクトリか。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: ディレクトリなら真
    pub(crate) fn is_directory(&self, id: NodeId) -> Answer<bool> {
        Ok(matches!(self.node(id)?.body, Body::Directory(_)))
    }

    /// `who` が `want` の全てをしてよいか。
    ///
    /// # 契約
    /// - 拒む: してよくなければ `Refusal::Denied`、特権の利用者なら `Failure::Unmeasured`
    /// - 後: 持ち主なら持ち主の、グループが同じならグループの、他なら残りの権限が `want` を含む
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&Self, NodeId, Identity, u16) -> Result<(), Failure>)]
    pub(crate) fn permit(&self, id: NodeId, who: Identity, want: u16) -> Answer<()> {
        if who.user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        let node = self.node(id)?;
        if granted(node.mode, node.owner, who) & want == want { Ok(()) } else { Err(Refusal::Denied.into()) }
    }

    /// `start` から名前をたどる。最後の区切りのシンボリックリンクは、`follow` か後ろに `/` があればたどる。
    ///
    /// # 契約
    /// - 拒む: 途中が無いかディレクトリでない、たどる権限が無い、リンクが多すぎれば `Refusal`、確かめていない名前なら `Failure::Unmeasured`
    /// - 後: 最後の区切りと、それを探したディレクトリと、指すもの (無ければ `None`)
    #[flux_rs::spec(fn(&Self, &Rules, Identity, NodeId, &[u8], bool) -> Result<Found, Failure>)]
    pub(crate) fn find(&self, rules: &Rules, who: Identity, start: NodeId, path: &[u8], follow: bool) -> Answer<Found> {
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
                    let node = directory.entries.get(&name).copied();
                    (Last::Named(name), node)
                }
            };
            let Some(id) = node else {
                return if is_last { Ok(Found { parent: at, last, node: None, slash }) } else { Err(Refusal::NoEntry.into()) };
            };
            if let Body::Link(to) = &self.node(id)?.body
                && (!is_last || slash || follow)
            {
                links = links.saturating_add(1);
                if links > rules.links_max {
                    return Err(Refusal::TooManyLinks.into());
                }
                let mut target = parts(rules, to)?;
                if let Some(end) = target.first_mut() {
                    end.slash |= slash;
                }
                rest.append(&mut target);
                if to.starts_with(b"/") {
                    at = Tree::ROOT;
                }
                continue;
            }
            if is_last {
                if slash && !self.is_directory(id)? {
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
    ///
    /// # 契約
    /// - 前: `at.node` は `None` @caller
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry`、書く権限が無ければ `Refusal::Denied`、名前でなければ `Failure`
    /// - 後: 新しいものの番号。名前は一つで、ディレクトリなら `..` は入れた所
    /// - 変える: self
    /// - 失敗: 変えうる self — 内部の食い違いのときだけ
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Rules, Identity, Found, NewBody, u16) -> Result<NodeId, Failure>)]
    pub(crate) fn create(&mut self, rules: &Rules, who: Identity, at: Found, body: NewBody, mode: u16) -> Answer<NodeId> {
        let name = named(at.last, Refusal::Exists)?;
        let parent = self.node(at.parent)?;
        if parent.names == 0 {
            return Err(Refusal::NoEntry.into());
        }
        let group = match rules.new_group {
            NewGroup::OfDirectory => parent.owner.group,
        };
        self.permit(at.parent, who, WRITE)?;
        let id = NodeId(self.next);
        self.next = self.next.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        let body = match body {
            NewBody::File => Body::File,
            NewBody::Link(to) => Body::Link(to),
            NewBody::Directory => {
                self.hold(at.parent);
                Body::Directory(Directory { entries: BTreeMap::new(), parent: at.parent })
            }
        };
        self.nodes.insert(id, Node { body, mode, owner: Identity { user: who.user, group }, names: 1, holds: 0 });
        self.directory_mut(at.parent)?.entries.insert(name, id);
        Ok(id)
    }

    /// 使っている数を増やす。
    ///
    /// # 契約
    /// - 前: `id` は木にある @caller
    /// - 後: 使っている数が一つ多い
    /// - 変える: self.nodes
    pub(crate) fn hold(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.holds = node.holds.saturating_add(1);
        }
    }

    /// 使い終える。名前も使っているものも無くなれば放し、ディレクトリなら `..` を使い終える。
    ///
    /// # 契約
    /// - 拒む: 使っていないものなら内部の食い違い
    /// - 後: 使っている数が一つ少ない。放したファイルの番号を返す (内容は呼ぶ側が捨てる)
    /// - 変える: self.nodes
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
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
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 放したものの種類。ディレクトリなら、呼ぶ側が `parent` を使い終える
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn collect(&mut self, id: NodeId) -> Answer<Collected> {
        let node = self.node(id)?;
        if node.names != 0 || node.holds != 0 {
            return Ok(Collected::Nothing);
        }
        let collected = match &node.body {
            Body::File => Collected::File,
            Body::Link(_) => Collected::Nothing,
            Body::Directory(directory) => Collected::Directory { parent: directory.parent },
        };
        self.nodes.remove(&id);
        Ok(collected)
    }

    /// `parent` の中の名前を外し、使われなくなれば放す。
    ///
    /// # 契約
    /// - 前: 名前は `parent` にあり、ディレクトリなら空 @caller
    /// - 拒む: 名前が無ければ内部の食い違い
    /// - 後: 名前は無い。放したファイルの番号を返す (内容は呼ぶ側が捨てる)
    /// - 変える: self.nodes
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    pub(crate) fn unname(&mut self, parent: NodeId, name: &Name) -> Answer<Option<NodeId>> {
        let id = self.directory_mut(parent)?.entries.remove(name).ok_or(Failure::Broken("外す名前が無い"))?;
        let node = self.node_mut(id)?;
        node.names = node.names.checked_sub(1).ok_or(Failure::Broken("名前の数が足りない"))?;
        match self.collect(id)? {
            Collected::Directory { parent } => self.release(parent),
            Collected::File => Ok(Some(id)),
            Collected::Nothing => Ok(None),
        }
    }

    /// 在るものに、もう一つの名前を付ける。
    ///
    /// # 契約
    /// - 前: `parent` に `name` は無く、`id` はディレクトリでない @caller
    /// - 拒む: 無いものか、`parent` がディレクトリでなければ `Failure`
    /// - 後: `parent` の `name` が `id` を指し、名前の数が一つ多い
    /// - 変える: self.nodes
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    pub(crate) fn name(&mut self, parent: NodeId, name: Name, id: NodeId) -> Answer<()> {
        let node = self.node_mut(id)?;
        node.names = node.names.saturating_add(1);
        self.directory_mut(parent)?.entries.insert(name, id);
        Ok(())
    }

    /// 名前を付け替える。ディレクトリなら `..` も変える。
    ///
    /// # 契約
    /// - 前: `from` の名前はあり、`to` の名前は無い @caller
    /// - 拒む: 元の名前が無いか、行き先がディレクトリでなければ内部の食い違い
    /// - 後: 元の名前は無く、新しい名前が同じものを指す
    /// - 変える: self.nodes
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    pub(crate) fn rename(&mut self, from: (NodeId, &Name), to: (NodeId, Name)) -> Answer<()> {
        let id = self.directory_mut(from.0)?.entries.remove(from.1).ok_or(Failure::Broken("付け替える名前が無い"))?;
        self.directory_mut(to.0)?.entries.insert(to.1, id);
        if self.is_directory(id)? {
            self.directory_mut(id)?.parent = to.0;
            self.hold(to.0);
            self.release(from.0)?;
        }
        Ok(())
    }

    /// `..` の指すディレクトリ。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `..` の指すもの
    pub(crate) fn parent(&self, id: NodeId) -> Answer<NodeId> {
        Ok(self.directory(id)?.parent)
    }

    /// ディレクトリ `id` が、`top` かその下にあるか。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `..` をたどって `top` に着けば真
    pub(crate) fn within(&self, id: NodeId, top: NodeId) -> Answer<bool> {
        let mut at = id;
        while at != top {
            let parent = self.parent(at)?;
            if parent == at {
                return Ok(false);
            }
            at = parent;
        }
        Ok(true)
    }

    /// 権限を変える。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 権限は `mode`
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&mut Self, NodeId, u16) -> Result<(), Failure>)]
    pub(crate) fn set_mode(&mut self, id: NodeId, mode: u16) -> Answer<()> {
        self.node_mut(id)?.mode = mode;
        Ok(())
    }

    /// `stat` の示すもの。`content` は、ファイルならその内容の長さ。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 種類・権限・リンク数・持ち主・大きさ
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self, &Rules, NodeId, u64) -> Result<Stat, Failure>)]
    pub(crate) fn stat(&self, rules: &Rules, id: NodeId, content: u64) -> Answer<Stat> {
        let node = self.node(id)?;
        let (kind, links, size) = match &node.body {
            Body::File => (Kind::File, node.names, content),
            Body::Link(to) => (Kind::Link, node.names, length(to.len())?),
            Body::Directory(directory) => {
                let entries = length(directory.entries.len())?;
                let links = match rules.directory_links {
                    DirectoryLinks::Entries => entries.saturating_add(2),
                };
                (Kind::Directory, links, rules.directory_size.each.saturating_mul(entries).saturating_add(rules.directory_size.empty))
            }
        };
        Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size })
    }

    /// 木が、名前・使っているもの・`..` について合っているかを確かめる。`users` は木の外で使っているものの全て。
    ///
    /// # 契約
    /// - 拒む: 合わない所があれば `Failure::Broken`
    /// - 後: どのものも、名前の数と使っている数が合い、名前か使っているものがある。名前のあるディレクトリは根の下にある
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, &[NodeId]) -> Result<(), Failure>)]
    pub(crate) fn audit(&self, users: &[NodeId]) -> Answer<()> {
        let mut names = BTreeMap::from([(Tree::ROOT, 1_u64)]);
        let mut holds: BTreeMap<NodeId, u64> = BTreeMap::new();
        for id in users {
            count(&mut holds, *id);
        }
        for (at, node) in &self.nodes {
            let Body::Directory(directory) = &node.body else { continue };
            for id in directory.entries.values() {
                count(&mut names, *id);
                if self.is_directory(*id)? && self.parent(*id)? != *at {
                    return Err(Failure::Broken("ディレクトリの親が、名前を持つ所と違う"));
                }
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
            if names.get(id).copied().unwrap_or_default() != node.names {
                return Err(Failure::Broken("名前の数が合わない"));
            }
            if holds.get(id).copied().unwrap_or_default() != node.holds {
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
///
/// # 契約
/// - 後: `id` の数が一つ多い
/// - 変える: counts
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(&mut BTreeMap<NodeId, u64>, NodeId))]
fn count(counts: &mut BTreeMap<NodeId, u64>, id: NodeId) {
    let count = counts.entry(id).or_default();
    *count = count.saturating_add(1);
}

/// 長さを 64 ビットの数にする。
///
/// # 契約
/// - 拒む: 64 ビットに収まらなければ内部の食い違い
/// - 後: 同じ長さ
///
/// 篩型で絞らない: 長さはどの値でも
#[flux_rs::spec(fn(usize) -> Result<u64, Failure>)]
pub(crate) fn length(len: usize) -> Answer<u64> {
    u64::try_from(len).map_err(|_| Failure::Broken("長さが 64 ビットに収まらない"))
}

/// 最後の区切りの名前。`.` と `..` なら `dots` で断る。
///
/// # 契約
/// - 拒む: `.` か `..` なら `dots`、根そのものなら `Failure::Unmeasured`
/// - 後: 名前
pub(crate) fn named(last: Last, dots: Refusal) -> Answer<Name> {
    match last {
        Last::Named(name) => Ok(name),
        Last::Here | Last::Up => Err(dots.into()),
        Last::Root => Err(Failure::Unmeasured(Case::Root)),
    }
}

/// 権限 `mode` と持ち主 `owner` のものに `who` のできること。
///
/// # 契約
/// - 後: 持ち主、グループ、残りのうち、初めに当てはまる三ビット @kani(the_first_class_that_fits_decides)
///
/// 篩型で絞らない: 権限はどの値でも
#[flux_rs::spec(fn(u16, Identity, Identity) -> u16)]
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
