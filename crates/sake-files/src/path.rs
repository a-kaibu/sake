//! 名前への操作。

use std::borrow::Cow;

use crate::shown::Shown;
use crate::descriptors::Unnamed;
use crate::open::{place, stored};
use crate::shown::Stat;
use crate::store::Store;
use crate::table::Target;
use crate::name::{Name, whole};
use crate::tree::{Body, End, Found, Last, NewBody, NodeId, RIGHTS, SEARCH, SET_GROUP, SET_USER, STICKY, WRITE, named};
use crate::{Answer, Case, Failure, Files, Manner, Names, Refusal};

/// `mknod` で作るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    /// 空の普通のファイル。
    File,
    /// 名前つきパイプ。
    Fifo,
    /// 装置。作るには特権が要る。
    Device,
    /// ソケットの節。
    Socket,
}

/// 名前をたどり始める所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// 今のディレクトリ。
    Current,
    /// 開いてあるディレクトリの記述子 (`openat` など)。
    Open(i32),
}

/// 名前と、たどり始める所。`/` で始まる名前は、いつも根から。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Path<'a> {
    /// たどり始める所。
    pub from: From,
    /// 名前。
    pub name: &'a [u8],
}

/// 名前を変える行き先に在るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replace {
    /// 置き換える。
    Over,
    /// 在れば断る。
    Never,
}

/// 確かめ終えた、名前の付け替え。
pub(crate) struct Move {
    pub(crate) from: (NodeId, Name),
    pub(crate) to: (NodeId, Name),
    /// 消す、行き先に在るもの。
    pub(crate) over: Option<NodeId>,
    /// 動かすものがディレクトリか。
    pub(crate) directory: bool,
}

impl<'a> Path<'a> {
    /// 今のディレクトリからの名前。
    ///
    /// # 契約
    /// - 後: 今のディレクトリから `name` をたどる @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 名前はどの長さでも
    #[must_use]
    pub const fn here(name: &'a [u8]) -> Path<'a> {
        Path { from: From::Current, name }
    }
}

impl<S: Store> Files<S> {
    /// 名前をたどる。
    pub(crate) fn find(&mut self, path: Path<'_>, end: End) -> Answer<Found> {
        whole(&self.rules, path.name)?;
        self.settle_descriptors()?;
        let start = match path.from {
            From::Open(fd) if !path.name.starts_with(b"/") => match self.table.description(fd)?.target {
                Target::Node(id) => id,
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => return Err(Refusal::NotDirectory.into()),
            },
            From::Current | From::Open(_) => self.tree.current()?,
        };
        self.tree.find(&self.rules, self.own.identity, start, path.name, end)
    }

    /// 名前の指す、在るもの。
    pub(crate) fn existing(&mut self, path: Path<'_>, follow: bool) -> Answer<NodeId> {
        self.find(path, if follow { End::Follow } else { End::Keep })?.node.ok_or(Failure::Refused(Refusal::NoEntry))
    }

    /// 新しいものを置ける、何も無い所。
    fn vacant(&mut self, path: Path<'_>) -> Answer<Found> {
        let found = self.find(path, match self.rules.manner {
            Manner::Xnu => End::Keep,
            Manner::Linux => End::Parent,
        })?;
        match (&found.last, found.node, self.rules.manner) {
            (Last::Root, _, Manner::Xnu) => Err(Failure::Unmeasured(Case::Root)),
            (Last::Long(refusal), _, _) => Err((*refusal).into()),
            (_, Some(_), _) => Err(Refusal::Exists.into()),
            (_, None, _) => Ok(found),
        }
    }

    /// 名前のものの `stat`。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければ `Failure`
    /// - 後: 種類・権限・リンク数・持ち主・大きさ。`follow` でなければ、最後のシンボリックリンクそのもの @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    pub fn stat(&mut self, path: Path<'_>, follow: bool) -> Answer<Stat> {
        let id = self.existing(path, follow)?;
        self.tree.look(id)?;
        self.show(id)
    }

    /// 今のディレクトリの `stat`。
    ///
    /// # 契約
    /// - 後: 種類・権限・リンク数・持ち主・大きさ @test(files_match_linux)
    pub fn stat_current(&self) -> Answer<Stat> {
        self.show(self.tree.current()?)
    }

    /// 名前のものに `want` の全てをしてよいか。ビットは 4 が読み、2 が書き、1 が実行。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれないか、権限が無ければ `Refusal`
    /// - 後: してよい @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn may(&mut self, path: Path<'_>, want: u16) -> Answer<()> {
        match self.existing(path, true) {
            Ok(id) => self.tree.permit(id, self.own.identity, want),
            Err(Failure::Unnamed(what)) => self.permit_unnamed(what, want),
            Err(other) => Err(other),
        }
    }

    /// 名前のものの示すもの。`stat` と違い、`/proc/<番号>/fd` のリンクの指すパイプや外の口も示す。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければ `Failure`
    /// - 後: 名前のものの状態 @test(processes_behave_like_linux)
    pub fn shown(&mut self, path: Path<'_>, follow: bool) -> Answer<Shown> {
        match self.stat(path, follow) {
            Ok(stat) => Ok(Shown::Node(stat)),
            Err(Failure::Unnamed(Unnamed::Pipe(id))) => self.table.pipe_state(id),
            Err(Failure::Unnamed(Unnamed::Outside { number, .. })) => Ok(Shown::Outside(number)),
            Err(Failure::Unnamed(Unnamed::Socket(id))) => self.table.socket_shown(id),
            Err(other) => Err(other),
        }
    }

    /// 今のディレクトリを変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは名前の指すもの @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree.places, self.store, self.tree
    /// - 失敗: 変えうる self.tree.places, self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn enter(&mut self, path: Path<'_>) -> Answer<()> {
        let id = self.existing(path, true)?;
        self.tree.directory(id)?;
        self.tree.permit(id, self.own.identity, SEARCH)?;
        let freed = self.tree.stand(self.tree.process(), Some(id))?;
        self.discard(freed)
    }

    /// 名前の指すものが、たどれるディレクトリか (`chroot` が根にできる条件)。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは変わらない @test(processes_behave_like_linux)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    pub fn searchable(&mut self, path: Path<'_>) -> Answer<()> {
        let id = self.existing(path, true)?;
        self.tree.directory(id)?;
        self.tree.permit(id, self.own.identity, SEARCH)
    }

    /// 権限を変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、持ち主でないか、属さないグループのものに set-group-ID を頼めば (Linux はその印だけを外す) `Refusal`
    /// - 後: 権限は `mode` の下の 12 ビット @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 権限はどの値でも (下の 12 ビットだけを使う)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn set_mode(&mut self, path: Path<'_>, mode: u16) -> Answer<()> {
        let id = self.existing(path, true)?;
        self.change_mode(id, mode)
    }

    /// 開いたものの権限を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前のものと同じ理由で変えられなければ `Refusal`、macOS のパイプか外の口なら `Failure::Unmeasured`
    /// - 後: 権限は `mode` の下の 12 ビット @test(files_match_linux)
    /// - 変える: self.tree, self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号と権限はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, u16) -> Result<(), Failure>)]
    pub fn set_mode_open(&mut self, fd: i32, mode: u16) -> Answer<()> {
        match self.table.description(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } => self.change_mode(id, mode),
            Target::PipeRead(id) | Target::PipeWrite(id) => match self.rules.manner {
                Manner::Linux if self.own.identity.user != 0 => self.table.set_pipe_mode(id, mode & 0o7777, self.tree.now()),
                Manner::Linux => Err(Failure::Unmeasured(Case::Superuser)),
                Manner::Xnu => Err(Failure::Unmeasured(Case::Outside)),
            },
            Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
            Target::Socket(id) | Target::Inet(id) | Target::Route(id) => {
                let now = self.tree.now();
                match self.rules.manner {
                    Manner::Linux if self.own.identity.user != 0 => {
                        let socket = self.table.socket_mut(id)?;
                        (socket.mode, socket.times.changed) = (mode & 0o7777, now);
                        Ok(())
                    }
                    Manner::Linux => Err(Failure::Unmeasured(Case::Superuser)),
                    Manner::Xnu => Err(Failure::Unmeasured(Case::Outside)),
                }
            }
        }
    }

    /// 木の中のものの権限を変える。
    #[flux_rs::spec(fn(&mut Self, NodeId, u16) -> Result<(), Failure>)]
    fn change_mode(&mut self, id: NodeId, mode: u16) -> Answer<()> {
        self.tree.plain(id)?;
        let owner = self.tree.node(id)?.owner;
        if self.own.identity.user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        let foreign = mode & SET_GROUP != 0 && owner.group != self.own.identity.group;
        let mode = match self.rules.manner {
            Manner::Xnu if foreign => return Err(Refusal::NotPermitted.into()),
            Manner::Linux if foreign => mode & !SET_GROUP,
            Manner::Xnu | Manner::Linux => mode,
        };
        if owner.user != self.own.identity.user {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.set_mode(id, mode & 0o7777)
    }

    /// ディレクトリを作る。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 空のディレクトリ。権限は `mode` から umask を外したもの (Linux は sticky の印も使う) @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 権限はどの値でも (OS の使うビットだけを使う)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn make_directory(&mut self, path: Path<'_>, mode: u16) -> Answer<()> {
        let found = self.vacant(path)?;
        let used = match self.rules.manner {
            Manner::Xnu => RIGHTS,
            Manner::Linux => RIGHTS | STICKY,
        };
        self.tree.create(&self.rules, self.own.identity, found, NewBody::Directory, mode & used & !self.own.mask).map(|_| ())
    }

    /// 名前をたどって、`special` を作る (mknod)。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、装置は置ける所でも `Refusal::NotPermitted` (特権が要る)
    /// - 後: 空のファイルか名前つきパイプかソケットの節。権限は `mode` から umask を外したもの @test(processes_behave_like_linux)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 権限はどの値でも (OS の使うビットだけを使う)
    pub fn make_node(&mut self, path: Path<'_>, special: Special, mode: u16) -> Answer<()> {
        let found = self.vacant_name(path)?;
        let mode = mode & (RIGHTS | SET_USER | SET_GROUP | STICKY) & !self.own.mask;
        match special {
            Special::File => self.fill(found, mode).map(|_| ()),
            Special::Fifo => self.tree.create(&self.rules, self.own.identity, found, NewBody::Fifo, mode).map(|_| ()),
            Special::Socket => self.tree.create(&self.rules, self.own.identity, found, NewBody::Socket, mode).map(|_| ()),
            Special::Device => {
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                Err(Refusal::NotPermitted.into())
            }
        }
    }

    /// 名前の最後に `/` の無い、何も無い所。
    fn vacant_name(&mut self, path: Path<'_>) -> Answer<Found> {
        let found = self.vacant(path)?;
        if found.slash { Err(Refusal::NoEntry.into()) } else { Ok(found) }
    }

    /// `to` を指すシンボリックリンクを作る。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: `to` のバイト列をそのまま持つリンク @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 名前はどの長さでも
    #[flux_rs::spec(fn(&mut Self, &[u8], Path) -> Result<(), Failure>)]
    pub fn make_link(&mut self, to: &[u8], path: Path<'_>) -> Answer<()> {
        let mode = match self.rules.manner {
            Manner::Xnu => RIGHTS & !self.own.mask,
            Manner::Linux => {
                whole(&self.rules, to)?;
                RIGHTS
            }
        };
        let found = self.vacant_name(path)?;
        self.tree.create(&self.rules, self.own.identity, found, NewBody::Link(to.into()), mode).map(|_| ())
    }

    /// シンボリックリンクの指す名前。
    ///
    /// # 契約
    /// - 拒む: 無ければ `Refusal::NoEntry`、リンクでなければ `Refusal::Invalid`
    /// - 後: 作ったときのバイト列 @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 名前はどれでも (無ければ断る)
    #[flux_rs::spec(fn(&mut Self, Path) -> Result<Cow<[u8]>, Failure>)]
    pub fn link_target(&mut self, path: Path<'_>) -> Answer<Cow<'_, [u8]>> {
        let id = self.existing(path, false)?;
        if self.rules.manner == Manner::Linux && matches!(self.tree.node(id)?.body, Body::Link(_)) {
            self.tree.accessed(id, self.rules.reading)?;
        }
        match &self.tree.node(id)?.body {
            Body::Link(to) => Ok(Cow::Borrowed(to)),
            Body::Magic(magic) => Ok(Cow::Owned(self.tree.pointed(*magic)?)),
            Body::File | Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => Err(Refusal::Invalid.into()),
        }
    }

    /// 在るものに、もう一つの名前を付ける。`follow` なら、元の名前の最後のシンボリックリンクをたどる。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、ディレクトリか、新しい名前が在るか、置けなければ `Refusal`
    /// - 後: 二つの名前が同じものを指す @test(every_case_answers_as_macos_did)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    pub fn link(&mut self, from: Path<'_>, follow: bool, to: Path<'_>) -> Answer<()> {
        let id = self.existing(from, follow)?;
        let found = match self.rules.manner {
            Manner::Xnu => {
                self.tree.linkable(id)?;
                let found = self.vacant_name(to)?;
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                found
            }
            Manner::Linux => {
                let found = self.vacant_name(to)?;
                self.tree.enterable(found.parent, self.own.identity)?;
                self.tree.linkable(id)?;
                found
            }
        };
        self.tree.name(found.parent, named(found.last, Refusal::Exists)?, id)
    }

    /// 名前を消す。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリか、消す権限が無ければ `Refusal`
    /// - 後: 名前は無い。他の名前も使うものも無ければ、内容も消える @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn unlink(&mut self, path: Path<'_>) -> Answer<()> {
        let (parent, name) = match self.rules.manner {
            Manner::Xnu => {
                let found = self.find(path, End::Keep)?;
                let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
                let name = named(found.last, Refusal::NotPermitted)?;
                if self.tree.is_directory(id)? {
                    return Err(Refusal::NotPermitted.into());
                }
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                (found.parent, name)
            }
            Manner::Linux => self.unlinked_by_linux(path)?,
        };
        let freed = self.tree.unname(parent, &name, self.rules.reading)?;
        self.discard(freed)
    }

    /// 空のディレクトリを消す。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、空でないか、消す権限が無ければ `Refusal`
    /// - 後: 名前は無い。使っているものがあれば、名前の無いまま残る @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときと、macOS で、空でないと断った時の読んだ印だけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn remove_directory(&mut self, path: Path<'_>) -> Answer<()> {
        let (parent, name) = match self.rules.manner {
            Manner::Xnu => {
                let found = self.find(path, End::Keep)?;
                let id = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
                let empty = self.tree.directory(id)?.is_empty();
                if found.last == Last::Here {
                    return Err(Refusal::Invalid.into());
                }
                self.tree.permit(found.parent, self.own.identity, WRITE)?;
                // (`..` の指すディレクトリには、たどってきたディレクトリが入っている)
                match named(found.last, Refusal::NotEmpty) {
                    Ok(name) if empty => (found.parent, name),
                    Ok(_) | Err(_) => {
                        // (空かを調べるのに読んでいる)
                        self.tree.accessed(id, self.rules.reading)?;
                        return Err(Refusal::NotEmpty.into());
                    }
                }
            }
            Manner::Linux => self.removed_by_linux(path)?,
        };
        let freed = self.tree.unname(parent, &name, self.rules.reading)?;
        self.discard(freed)
    }

    /// 名前のファイルの長さを変える。
    ///
    /// # 契約
    /// - 拒む: 負の長さなら `Refusal::Invalid`、無いか、ディレクトリか、書く権限が無ければ `Refusal`
    /// - 後: 長さは `size` で、伸びた所は 0 @test(every_case_answers_as_macos_did) @test(resizing_to_the_same_length_matches_linux)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときと、Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 負の長さを、名前より先に断る @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 長さはどの値でも (負なら断る)
    #[flux_rs::spec(fn(&mut Self, Path, i64) -> Result<(), Failure>)]
    pub fn resize(&mut self, path: Path<'_>, size: i64) -> Answer<()> {
        let size = place(size)?;
        let id = self.existing(path, true)?;
        if self.tree.is_directory(id)? {
            return Err(Refusal::IsDirectory.into());
        }
        self.tree.permit(id, self.own.identity, WRITE)?;
        self.idle(id)?;
        // (Linux の tmpfs は、名前で呼ばれて長さが同じなら、捨てる内容を置いていなければ時刻を残さない)
        let kept = self.store.size(id.get()).map_err(stored)? == size && self.store.held(id.get()).map_err(stored)? == 0;
        if self.rules.manner == Manner::Linux && kept { self.disown(id) } else { self.cut(id, size) }
    }

    /// 名前を変える。
    ///
    /// # 契約
    /// - 拒む: 元が無いか、種類が合わないか、自分の下へ動かすか、置き換えるディレクトリが空でないか、権限が無ければ `Refusal`
    /// - 後: 元の名前は無く、行き先の名前が同じものを指す。二つが同じものなら何も変えない @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 確かめる順は OS の通り @test(every_case_answers_as_macos_did)
    pub fn rename(&mut self, from: Path<'_>, to: Path<'_>, replace: Replace) -> Answer<()> {
        let planned = match (self.rules.manner, replace) {
            (Manner::Xnu, Replace::Over) => self.moved_by_xnu(from, to)?,
            (Manner::Xnu, Replace::Never) => return Err(Failure::Unmeasured(Case::KeepingRename)),
            (Manner::Linux, _) => self.moved_by_linux(from, to, replace)?,
        };
        let Some(Move { from, to, over, directory }) = planned else { return Ok(()) };
        self.replaceable(directory, over)?;
        // (Linux は、置き換えた名前の位置を引き継ぐ)
        let place = self.tree.directory(to.0)?.place(&to.1);
        let freed = if over.is_some() { self.tree.unname(to.0, &to.1, self.rules.reading)? } else { None };
        self.tree.rename((from.0, &from.1), to, place)?;
        self.discard(freed)
    }

    /// ディレクトリで置き換えるディレクトリが、空か。
    fn replaceable(&self, directory: bool, over: Option<NodeId>) -> Answer<()> {
        match over {
            Some(over) if directory && !self.tree.directory(over)?.is_empty() => Err(Refusal::NotEmpty.into()),
            Some(_) | None => Ok(()),
        }
    }

    /// macOS の確かめ方での、名前の付け替え。
    fn moved_by_xnu(&mut self, from: Path<'_>, to: Path<'_>) -> Answer<Option<Move>> {
        let source = self.find(from, End::Keep)?;
        let id = source.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let target = self.find(to, End::Keep)?;
        let directory = self.tree.is_directory(id)?;
        let old = named(source.last, Refusal::Invalid)?;
        let new = named(target.last, Refusal::Invalid)?;
        if target.node.is_none() && target.slash && !directory {
            return Err(Refusal::NoEntry.into());
        }
        // 置き換えるディレクトリは、入れるディレクトリの代わりに、それ自身の権限を問われる。
        let into = match target.node {
            Some(over) => match (directory, self.tree.is_directory(over)?) {
                (true, false) => return Err(Refusal::NotDirectory.into()),
                (false, true) => return Err(Refusal::IsDirectory.into()),
                (true, true) => over,
                (false, false) => target.parent,
            },
            None => target.parent,
        };
        if directory && (target.parent == id || self.tree.parent(target.parent)? == id) {
            return Err(Refusal::Invalid.into());
        }
        self.tree.permit(source.parent, self.own.identity, WRITE)?;
        if into != source.parent {
            if directory {
                // (`..` が変わる)
                self.tree.permit(id, self.own.identity, WRITE)?;
            }
            self.tree.permit(into, self.own.identity, WRITE)?;
        }
        if directory && self.tree.within(target.parent, id)? {
            return Err(Refusal::Invalid.into());
        }
        // 同じものの名前どうしなら何もしない。ただし、大文字と小文字だけが違う綴りに変えるなら、綴りを変える。
        let respelled = source.parent == target.parent && old == new && old.spelled() != new.spelled();
        if target.node == Some(id) && !respelled {
            return Ok(None);
        }
        Ok(Some(Move { directory, from: (source.parent, old), to: (target.parent, new), over: target.node.filter(|_| !respelled) }))
    }

    /// 根から今のディレクトリまでの名前。`/` で始まる。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら `Refusal::NoEntry`、名前を元の字のまま覚えていない置き場所なら `Failure::Unmeasured`
    /// - 後: 根からたどると今のディレクトリに着く @test(files_match_linux)
    ///
    /// 篩型で絞らない: 数を受け取らない
    pub fn current(&self) -> Answer<Vec<u8>> {
        match self.rules.names {
            Names::Exact => self.tree.path(self.tree.current()?),
            Names::FoldCase => Err(Failure::Unmeasured(Case::NameBytes)),
        }
    }

    /// 開いてあるディレクトリを、今のディレクトリにする。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは記述子の指すもの @test(a_directory_is_entered_through_its_descriptor)
    /// - 変える: self.tree.places, self.store, self.tree
    /// - 失敗: 変えうる self.tree.places, self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn enter_open(&mut self, fd: i32) -> Answer<()> {
        self.enter(Path { from: From::Open(fd), name: b"." })
    }
}
