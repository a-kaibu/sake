//! ディレクトリの木: 名前をたどる、つなぐ、外す、使われなくなったものを放す。

use std::collections::BTreeMap;

use crate::directory::Directory;
use crate::name::{Name, Part, Step, parts};
use crate::program::Program;
use crate::shown::{Kind, Stat};
use crate::store::PAGE;
use crate::times::{Time, Times, Touch};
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

/// ものの中身。ファイルの内容は置き場所が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// 普通のファイル。
    File,
    /// ディレクトリ。
    Directory(Directory),
    /// シンボリックリンクと、その指す名前。
    Link(Box<[u8]>),
    /// 動いているプログラムを指すリンク (`/proc/<番号>/exe`)。名前を通らずに、ファイルそのものを指す。
    Program,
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
    /// カーネルがプロセスを見せるために作ったもの (`/proc` の下) か。知っている名前だけがあり、大きさと時刻は持たない。
    system: bool,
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
    /// 動いているプログラムを指すリンク。
    Program,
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
    /// 動いているプログラム。
    program: Option<Program>,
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
    #[flux_rs::spec(fn(Identity, u16, Time) -> Self)]
    pub(crate) fn new(owner: Identity, mode: u16, now: Time) -> Tree {
        let body = Body::Directory(Directory::new(Tree::ROOT));
        let root = Node { body, mode, owner, names: 1, times: Times::new(now), holds: 0, system: false };
        Tree { nodes: BTreeMap::from([(Tree::ROOT, root)]), next: 1, now, program: None }
    }

    /// 番号のもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 番号のもの
    pub(crate) fn node(&self, id: NodeId) -> Answer<&Node> {
        self.nodes.get(&id).ok_or(Failure::Broken("番号のものが木に無い"))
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

    /// この後の操作の時刻を決める。
    ///
    /// # 契約
    /// - 後: 今の時刻は `now`
    /// - 変える: self.now
    pub(crate) const fn set_now(&mut self, now: Time) {
        self.now = now;
    }

    /// 今の時刻。
    ///
    /// # 契約
    /// - 後: 最後に決めた時刻
    pub(crate) const fn now(&self) -> Time {
        self.now
    }

    /// 読んだことを残す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 読んだ時刻は [`Times::read`] の通り
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    pub(crate) fn accessed(&mut self, id: NodeId, reading: Reading) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.times.note_read(now, reading);
        Ok(())
    }

    /// 内容を変えたことを残す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 変えた時刻の二つが今の時刻
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    pub(crate) fn written(&mut self, id: NodeId) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.times.note_write(now);
        Ok(())
    }

    /// 状態を変えたことを残す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 状態を変えた時刻が今の時刻
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn altered(&mut self, id: NodeId) -> Answer<()> {
        let now = self.now;
        self.node_mut(id)?.times.changed = now;
        Ok(())
    }

    /// 時刻を頼まれた値にする。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 時刻は [`Times::touch`] の通り
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    pub(crate) fn touch(&mut self, id: NodeId, touch: Touch) -> Answer<()> {
        let now = self.now;
        let node = self.nodes.get_mut(&id).ok_or(Failure::Broken("番号のものが木に無い"))?;
        node.times.touch(touch, now);
        Ok(())
    }

    /// 番号のディレクトリの中身。
    ///
    /// # 契約
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: ディレクトリの中身
    pub(crate) fn directory(&self, id: NodeId) -> Answer<&Directory> {
        match &self.node(id)?.body {
            Body::Directory(directory) => Ok(directory),
            Body::File | Body::Link(_) | Body::Program => Err(Refusal::NotDirectory.into()),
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
            Body::File | Body::Link(_) | Body::Program => Err(Refusal::NotDirectory.into()),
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

    /// ものの種類。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 中身の種類
    pub(crate) fn kind(&self, id: NodeId) -> Answer<Kind> {
        Ok(match self.node(id)?.body {
            Body::File => Kind::File,
            Body::Directory(_) => Kind::Directory,
            Body::Link(_) | Body::Program => Kind::Link,
        })
    }

    /// 名前を失ったか (使われているので残っているもの)。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 指す名前が無ければ真
    pub(crate) fn is_nameless(&self, id: NodeId) -> Answer<bool> {
        Ok(self.node(id)?.names == 0)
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

    /// `start` から名前をたどる。最後の区切りは `end` の通りに扱う。
    ///
    /// # 契約
    /// - 拒む: 途中が無いかディレクトリでない、たどる権限が無い、リンクが多すぎるか、作る名前が `/` で終われば `Refusal`、確かめていない名前なら `Failure::Unmeasured`
    /// - 後: 最後の区切りと、それを探したディレクトリと、指すもの (無ければ `None`)。Linux なら、たどったリンクは読んだことになる
    /// - 変える: self
    /// - 失敗: 変えうる self — Linux で、たどったリンクの読んだ時刻だけ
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
            if follows && self.node(id)?.body == Body::Program {
                let program = self.program.as_ref().ok_or(Failure::Broken("動いているプログラムが無い"))?;
                // (指すのは、いつも普通のファイル)
                return if is_last && !slash { Ok(Found { parent: program.parent, last: Last::Program, node: Some(program.node), slash }) } else { Err(Refusal::NotDirectory.into()) };
            }
            if let Body::Link(to) = &self.node(id)?.body
                && follows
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
        let (group, mode) = match rules.new_group {
            NewGroup::OfDirectory => (parent.owner.group, mode),
            NewGroup::OfCreator if parent.mode & SET_GROUP == 0 => (who.group, mode),
            NewGroup::OfCreator => (parent.owner.group, match body {
                NewBody::Directory => mode | SET_GROUP,
                NewBody::File if mode & (SET_GROUP | GROUP_RUN) == SET_GROUP | GROUP_RUN && parent.owner.group != who.group => mode & !SET_GROUP,
                NewBody::File | NewBody::Link(_) | NewBody::Program => mode,
            }),
        };
        self.permit(at.parent, who, WRITE)?;
        self.add((at.parent, name), body, Identity { user: who.user, group }, mode)
    }

    /// ディレクトリの空いている名前に、新しいものを置く。
    ///
    /// # 契約
    /// - 前: 名前は空いている @caller
    /// - 拒む: ディレクトリでなければ `Refusal::NotDirectory`、番号を使い切れば内部の食い違い
    /// - 後: 新しいものの番号。名前は一つで、ディレクトリなら `..` は入れた所
    /// - 変える: self
    /// - 失敗: 変えうる self — 内部の食い違いのときだけ
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&mut Self, (NodeId, Name), NewBody, Identity, u16) -> Result<NodeId, Failure>)]
    fn add(&mut self, at: (NodeId, Name), body: NewBody, owner: Identity, mode: u16) -> Answer<NodeId> {
        let (at, name) = at;
        let id = NodeId(self.next);
        self.next = self.next.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        let inner = u64::from(matches!(body, NewBody::Directory));
        let body = match body {
            NewBody::File => Body::File,
            NewBody::Link(to) => Body::Link(to),
            NewBody::Program => Body::Program,
            NewBody::Directory => {
                self.hold(at);
                Body::Directory(Directory::new(at))
            }
        };
        self.nodes.insert(id, Node { body, mode, owner, names: 1, times: Times::new(self.now), holds: 0, system: false });
        self.written(at)?;
        let parent = self.directory_mut(at)?;
        parent.insert(name, id, None);
        parent.directories = parent.directories.saturating_add(inner);
        Ok(id)
    }

    /// 権限を確かめずに、根からの名前 `path` のものを置く。途中に無いディレクトリは、`above` の持つ、誰でもたどれるものを作る。
    ///
    /// # 契約
    /// - 拒む: 途中がディレクトリでないか、名前が長すぎるか、もう在れば `Refusal`
    /// - 後: 入れたディレクトリと名前と、新しいものの番号
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Rules, &[u8], NewBody, Identity, Identity, u16) -> Result<Program, Failure>)]
    pub(crate) fn plant(&mut self, rules: &Rules, path: &[u8], body: NewBody, above: Identity, owner: Identity, mode: u16) -> Answer<Program> {
        let mut rest = parts(rules, path)?;
        let mut at = Tree::ROOT;
        while let Some(Step { part, .. }) = rest.pop() {
            let name = match part {
                Part::Here => continue,
                Part::Up => {
                    at = self.parent(at)?;
                    continue;
                }
                Part::Long => return Err(Refusal::TooLong.into()),
                Part::Named(name) => name,
            };
            let there = self.directory(at)?.entry(&name);
            at = match there {
                Some(_) if rest.is_empty() => return Err(Refusal::Exists.into()),
                Some(id) => id,
                None if rest.is_empty() => {
                    let node = self.add((at, name.clone()), body, owner, mode)?;
                    return Ok(Program { node, parent: at, name, gone: false });
                }
                None => self.add((at, name), NewBody::Directory, above, OPEN_DIRECTORY)?,
            };
        }
        Err(Refusal::Exists.into())
    }

    /// カーネルがプロセスを見せるために作ったものにする。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: [`Tree::plain`] が断る
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    pub(crate) fn belong_to_system(&mut self, id: NodeId) -> Answer<()> {
        self.node_mut(id)?.system = true;
        Ok(())
    }

    /// カーネルがプロセスを見せるために作ったものでないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: `/proc` の下のものなら、確かめていない使い方として止める
    /// - 後: 普通に作ったもの
    pub(crate) fn plain(&self, id: NodeId) -> Answer<()> {
        if self.node(id)?.system { Err(Failure::Unmeasured(Case::Processes)) } else { Ok(()) }
    }

    /// 動いているプログラム。
    ///
    /// # 契約
    /// - 拒む: まだ始めていなければ `None`
    /// - 後: 最後に [`Tree::run`] したもの
    pub(crate) const fn program(&self) -> Option<&Program> {
        self.program.as_ref()
    }

    /// 動いているプログラムを替え、前のプログラムを使い終える。
    ///
    /// # 契約
    /// - 前: `program` のファイルとディレクトリは木にある @caller
    /// - 拒む: 内部の食い違い
    /// - 後: `program` のファイルとディレクトリを使っている。放したファイルの番号を返す (内容は呼ぶ側が捨てる)
    /// - 変える: self
    /// - 失敗: 変えうる self — 内部の食い違いのときだけ
    pub(crate) fn run(&mut self, program: Program) -> Answer<Option<NodeId>> {
        self.hold(program.node);
        self.hold(program.parent);
        let Some(before) = self.program.replace(program) else { return Ok(None) };
        self.release(before.parent)?;
        self.release(before.node)
    }

    /// 動いているプログラムの名前。名前が外れていれば、外れたときの名前と ` (deleted)`。
    ///
    /// # 契約
    /// - 拒む: プログラムが無ければ内部の食い違い
    /// - 後: 根からの名前 @test(running_programs_match_linux)
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<Vec<u8>, Failure>)]
    pub(crate) fn program_path(&self) -> Answer<Vec<u8>> {
        let program = self.program.as_ref().ok_or(Failure::Broken("動いているプログラムが無い"))?;
        let mut path = self.way(program.parent, true)?;
        if path != b"/" {
            path.push(b'/');
        }
        path.extend_from_slice(program.name.bytes());
        if program.gone {
            path.extend_from_slice(b" (deleted)");
        }
        Ok(path)
    }

    /// もう一つの名前を付けられるか。
    ///
    /// # 契約
    /// - 拒む: ディレクトリなら `Refusal::NotPermitted`
    /// - 後: ディレクトリでない
    pub(crate) fn linkable(&self, id: NodeId) -> Answer<()> {
        self.plain(id)?;
        if self.is_directory(id)? { Err(Refusal::NotPermitted.into()) } else { Ok(()) }
    }

    /// `parent` に新しい名前を入れてよいか (Linux の順)。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry`、書く権限が無ければ `Refusal::Denied`
    /// - 後: 入れてよい
    pub(crate) fn enterable(&self, parent: NodeId, who: Identity) -> Answer<()> {
        if self.node(parent)?.names == 0 {
            return Err(Refusal::NoEntry.into());
        }
        self.permit(parent, who, WRITE)
    }

    /// `parent` の中の `id` の名前を外してよいか (Linux の順)。
    ///
    /// # 契約
    /// - 拒む: 書く権限が無ければ `Refusal::Denied`、sticky のディレクトリの、どちらの持ち主でもないものなら `Refusal::NotPermitted`
    /// - 後: 外してよい
    pub(crate) fn removable(&self, parent: NodeId, id: NodeId, who: Identity) -> Answer<()> {
        self.permit(parent, who, WRITE)?;
        let parent = self.node(parent)?;
        let own = who.user == parent.owner.user || who.user == self.node(id)?.owner.user;
        if parent.mode & STICKY != 0 && !own { Err(Refusal::NotPermitted.into()) } else { Ok(()) }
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
            Body::Link(_) | Body::Program => Collected::Nothing,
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
        let id = self.directory_mut(parent)?.remove(name).ok_or(Failure::Broken("外す名前が無い"))?;
        let node = self.node_mut(id)?;
        node.names = node.names.checked_sub(1).ok_or(Failure::Broken("名前の数が足りない"))?;
        self.altered(id)?;
        self.written(parent)?;
        if self.is_directory(id)? {
            self.count_out(parent)?;
            self.directory_mut(id)?.lost = Some(name.clone());
        }
        if let Some(program) = self.program.as_mut().filter(|program| program.is(parent, name)) {
            program.gone = true;
        }
        match self.collect(id)? {
            Collected::Directory { parent } => self.release(parent),
            Collected::File => Ok(Some(id)),
            Collected::Nothing => Ok(None),
        }
    }

    /// 中のディレクトリの数を一つ減らす。
    ///
    /// # 契約
    /// - 前: `parent` から、中のディレクトリの名前を外した @caller
    /// - 拒む: 中のディレクトリが無ければ内部の食い違い
    /// - 後: 中のディレクトリの数が一つ少ない
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    fn count_out(&mut self, parent: NodeId) -> Answer<()> {
        let parent = self.directory_mut(parent)?;
        parent.directories = parent.directories.checked_sub(1).ok_or(Failure::Broken("中のディレクトリの数が足りない"))?;
        Ok(())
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
        self.directory_mut(parent)?.insert(name, id, None);
        self.altered(id)?;
        self.written(parent)
    }

    /// 名前を付け替える。ディレクトリなら `..` も変える。`place` は、先に外した、置き換える名前の位置。
    ///
    /// # 契約
    /// - 前: `from` の名前はあり、`to` の名前は無い @caller
    /// - 拒む: 元の名前が無いか、行き先がディレクトリでなければ内部の食い違い
    /// - 後: 元の名前は無く、新しい名前が同じものを指す
    /// - 変える: self.nodes
    /// - 失敗: 変えうる self.nodes — 内部の食い違いのときだけ
    ///
    /// 篩型で絞らない: 位置はどの値でも (行き先のディレクトリが付けたもの)
    #[flux_rs::spec(fn(&mut Self, (NodeId, &Name), (NodeId, Name), Option<i64>) -> Result<(), Failure>)]
    pub(crate) fn rename(&mut self, from: (NodeId, &Name), to: (NodeId, Name), place: Option<i64>) -> Answer<()> {
        let id = self.directory_mut(from.0)?.remove(from.1).ok_or(Failure::Broken("付け替える名前が無い"))?;
        self.directory_mut(to.0)?.insert(to.1.clone(), id, place);
        if let Some(program) = self.program.as_mut().filter(|program| program.is(from.0, from.1)) {
            (program.parent, program.name) = (to.0, to.1);
            self.hold(to.0);
            self.release(from.0)?;
        }
        self.altered(id)?;
        self.written(from.0)?;
        self.written(to.0)?;
        if self.is_directory(id)? {
            self.count_out(from.0)?;
            let into = self.directory_mut(to.0)?;
            into.directories = into.directories.saturating_add(1);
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

    /// 根からディレクトリ `id` までの名前。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry`、ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `/` で始まり、根そのものなら `/` だけ
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, NodeId) -> Result<Vec<u8>, Failure>)]
    pub(crate) fn path(&self, id: NodeId) -> Answer<Vec<u8>> {
        self.way(id, false)
    }

    /// 根からディレクトリ `id` までの名前。`lost` なら、消されたディレクトリは消したときの名前で示す。
    ///
    /// # 契約
    /// - 拒む: `lost` でなく、消されたディレクトリなら `Refusal::NoEntry`、ディレクトリでなければ `Refusal::NotDirectory`
    /// - 後: `/` で始まり、根そのものなら `/` だけ
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, NodeId, bool) -> Result<Vec<u8>, Failure>)]
    fn way(&self, id: NodeId, lost: bool) -> Answer<Vec<u8>> {
        let (mut at, mut names) = (id, Vec::new());
        while at != Tree::ROOT {
            let directory = self.directory(at)?;
            let parent = directory.parent;
            let name = self.directory(parent)?.name_of(at).or(directory.lost.as_ref().filter(|_| lost));
            names.push(name.ok_or(Failure::Refused(Refusal::NoEntry))?);
            at = parent;
        }
        let mut path = Vec::new();
        for name in names.iter().rev() {
            path.push(b'/');
            path.extend_from_slice(name.bytes());
        }
        if path.is_empty() {
            path.push(b'/');
        }
        Ok(path)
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
        self.altered(id)
    }

    /// 内容を変える操作が、実行すると持ち主やグループになる印を外す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 権限は `mode`。時刻は、内容を変える操作が自分で残すので、変わらない @test(resizing_to_the_same_length_matches_linux)
    /// - 変える: self.nodes
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 権限はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, NodeId, u16) -> Result<(), Failure>)]
    pub(crate) fn strip(&mut self, id: NodeId, mode: u16) -> Answer<()> {
        self.node_mut(id)?.mode = mode;
        Ok(())
    }

    /// `stat` の示すもの。`content` は、ファイルならその内容の長さ、`held` はそれを置いている所の大きさ。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 種類・権限・リンク数・持ち主・大きさ
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self, &Rules, NodeId, u64, u64) -> Result<Stat, Failure>)]
    pub(crate) fn stat(&self, rules: &Rules, id: NodeId, content: u64, held: u64) -> Answer<Stat> {
        self.plain(id)?;
        let node = self.node(id)?;
        let (mut held, kind) = (held, self.kind(id)?);
        let (links, size) = match &node.body {
            Body::File | Body::Program => (node.names, content),
            Body::Link(to) => {
                if to.len() > rules.link_inline {
                    held = LINK_PAGE;
                }
                (node.names, length(to.len())?)
            }
            Body::Directory(directory) => {
                let entries = length(directory.len())?;
                let links = match rules.directory_links {
                    DirectoryLinks::Entries => entries.saturating_add(2),
                    // (消されたディレクトリは、`.` の数も失う)
                    DirectoryLinks::Directories if node.names == 0 => 0,
                    DirectoryLinks::Directories => directory.directories.saturating_add(2),
                };
                (links, rules.directory_size.each.saturating_mul(entries).saturating_add(rules.directory_size.empty))
            }
        };
        Ok(Stat { number: id.0, kind, mode: node.mode, links, owner: node.owner, size, held, times: node.times })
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
    /// 動いているプログラムを指すリンク。
    Program,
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
        Last::Long(refusal) => Err(refusal.into()),
        Last::Program => Err(Failure::Unmeasured(Case::Processes)),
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
