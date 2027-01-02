//! 名前への操作。

mod linked;
mod chroot;
mod follow;
mod links;
pub use follow::Links;

use crate::Kind;
use crate::tree::mounts::Spot;
use crate::{Answer, Case, Failure, Files, Manner, Refusal};
use crate::descriptors::Unnamed;
use crate::name::{Name, whole};
use crate::shown::{Shown, Stat};
use crate::store::Store;
use crate::table::Target;
use crate::tree::{End, Found, Last, NewBody, NodeId, Reached, RIGHTS, SEARCH, SET_GROUP, SET_USER, STICKY, WRITE};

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
            From::Open(fd) if !path.name.starts_with(b"/") => match self.table.located(fd)?.target {
                Target::Node(id) => self.tree.mounts.opened_at(self.table.description_id(fd)?, id),
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => return Err(Refusal::NotDirectory.into()),
            },
            From::Current | From::Open(_) => self.tree.current()?,
        };
        self.tree.find(&self.rules, self.own, start, path.name, end)
    }

    /// 名前の指す、在るもの。
    pub(crate) fn existing(&mut self, path: Path<'_>, follow: Links) -> Answer<Spot> {
        self.find(path, follow.end())?.node.ok_or(Failure::Refused(Refusal::NoEntry))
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
            (Last::Unusable, _, _) => Err(Refusal::IllegalSequence.into()),
            (_, Some(_), _) => Err(Refusal::Exists.into()),
            (_, None, _) => Ok(found),
        }
    }

    /// 名前のものの `stat`。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければ `Failure`
    /// - 後: 種類・権限・リンク数・持ち主・大きさ。`follow` が `Keep` なら、最後のシンボリックリンクそのもの @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    pub fn stat(&mut self, path: Path<'_>, follow: Links) -> Answer<Stat> {
        let id = self.existing(path, follow)?.node;
        self.tree.look(id)?;
        self.show(id)
    }

    /// 今のディレクトリの `stat`。
    ///
    /// # 契約
    /// - 後: 種類・権限・リンク数・持ち主・大きさ @test(files_match_linux)
    pub fn stat_current(&self) -> Answer<Stat> {
        self.show(self.tree.current()?.node)
    }

    /// 名前のものに `want` の全てをしてよいか。ビットは 4 が読み、2 が書き、1 が実行。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれないか、権限が無ければ `Refusal`
    /// - 後: してよい @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn may(&mut self, path: Path<'_>, want: u16) -> Answer<()> {
        match self.existing(path, Links::Follow) {
            Ok(spot) => self.may_through(spot, want),
            Err(Failure::Unnamed(what)) => self.permit_unnamed(what, want),
            Err(other) => Err(other),
        }
    }

    /// `spot` を通った繋ぎの旗も合わせて、`want` の全てをしてよいか。
    fn may_through(&self, spot: Spot, want: u16) -> Answer<()> {
        let flags = self.tree.mounts.flags(spot.mount);
        let kind = self.tree.kind(spot.node)?;
        if want & SEARCH != 0 && kind == Kind::File && flags.noexec {
            return Err(Refusal::Denied.into());
        }
        self.tree.permit(spot.node, self.own, want)?;
        if want & WRITE != 0 && matches!(kind, Kind::File | Kind::Directory | Kind::Link) { self.tree.writable(spot.mount) } else { Ok(()) }
    }

    /// 名前のものの示すもの。`stat` と違い、`/proc/<番号>/fd` のリンクの指すパイプや外の口も示す。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければ `Failure`
    /// - 後: 名前のものの状態 @test(processes_behave_like_linux)
    pub fn shown(&mut self, path: Path<'_>, follow: Links) -> Answer<Shown> {
        match self.stat(path, follow) {
            Ok(stat) => Ok(Shown::Node(stat)),
            Err(Failure::Unnamed(Unnamed::Pipe(id))) => self.table.pipe_state(id),
            Err(Failure::Unnamed(Unnamed::Outside { number, .. })) => Ok(Shown::Outside(number)),
            Err(Failure::Unnamed(Unnamed::Socket(id))) => self.table.socket_shown(id),
            Err(Failure::Unnamed(Unnamed::Counter | Unnamed::Alarm | Unnamed::Signals | Unnamed::Watcher | Unnamed::Notifier | Unnamed::Process | Unnamed::Listener)) => Ok(Shown::Anonymous),
            Err(Failure::Unnamed(Unnamed::Ring(id))) => self.table.ring_shown(id),
            Err(other) => Err(other),
        }
    }

    /// 今のディレクトリを変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、ディレクトリでないか、たどる権限が無ければ `Refusal`
    /// - 後: 今のディレクトリは名前の指すもの @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree.places, self.store, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    pub fn enter(&mut self, path: Path<'_>) -> Answer<()> {
        let spot = self.existing(path, Links::Follow)?;
        self.tree.directory(spot.node)?;
        self.tree.permit(spot.node, self.own, SEARCH)?;
        let freed = self.tree.stand(self.tree.process(), Some(spot))?;
        self.discard(freed)?;
        self.sweep()
    }

    /// 権限を変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、持ち主でないか、属さないグループのものに set-group-ID を頼めば (Linux はその印だけを外す) `Refusal`
    /// - 後: 権限は `mode` の下の 12 ビット @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — Linux で、たどったリンクの読んだ時刻だけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn set_mode(&mut self, path: Path<'_>, mode: u16) -> Answer<()> {
        let reached = self.reach(path, Links::Follow)?;
        self.change_mode(&reached, mode)
    }

    /// 開いたものの権限を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前のものと同じ理由で変えられなければ `Refusal`、macOS のパイプか外の口なら `Failure::Unmeasured`
    /// - 後: 権限は `mode` の下の 12 ビット @test(files_match_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, u16) -> Result<(), Failure>)]
    pub fn set_mode_open(&mut self, fd: i32, mode: u16) -> Answer<()> {
        match self.table.description(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => {
                let reached = self.reach_open(fd, id)?;
                self.change_mode(&reached, mode)
            }
            Target::PipeRead(id) | Target::PipeWrite(id) => match self.rules.manner {
                Manner::Linux if self.own.identity.user != 0 => self.table.set_pipe_mode(id, mode & 0o7777, self.tree.now()),
                Manner::Linux => Err(Failure::Unmeasured(Case::Superuser)),
                Manner::Xnu => Err(Failure::Unmeasured(Case::Outside)),
            },
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => Err(Refusal::NotSupported.into()),
            // (輪の節は作った利用者のもので、変えた結果は確かめていない)
            Target::Ring(_) | Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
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
    #[flux_rs::spec(fn(&mut Self, &Reached, u16) -> Result<(), Failure>)]
    pub(crate) fn change_mode(&mut self, reached: &Reached, mode: u16) -> Answer<()> {
        let id = reached.node;
        self.tree.writable(reached.mount)?;
        if self.immutable(id)? {
            return Err(Refusal::NotPermitted.into());
        }
        let owner = self.tree.node(id)?.owner;
        if self.own.identity.user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        // Linux は、/proc の中のものの権限を誰にも変えさせない。/dev の装置は root の持ち物。
        if self.rules.manner == Manner::Linux && (self.tree.on_proc(id)? || owner.user != self.own.identity.user) {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.plain(id)?;
        let foreign = mode & SET_GROUP != 0 && owner.group != self.own.identity.group;
        let mode = match self.rules.manner {
            Manner::Xnu if foreign => return Err(Refusal::NotPermitted.into()),
            Manner::Linux if foreign => mode & !SET_GROUP,
            Manner::Xnu | Manner::Linux => mode,
        };
        if owner.user != self.own.identity.user {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.set_mode(reached, mode & 0o7777)
    }

    /// ディレクトリを作る。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 空のディレクトリ。権限は `mode` から umask を外したもの (Linux は sticky の印も使う) @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.tree — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, Path, u16) -> Result<(), Failure>)]
    pub fn make_directory(&mut self, path: Path<'_>, mode: u16) -> Answer<()> {
        let found = self.vacant(path)?;
        let used = match self.rules.manner {
            Manner::Xnu => RIGHTS,
            Manner::Linux => RIGHTS | STICKY,
        };
        self.tree.create(&self.rules, self.own, found, NewBody::Directory, mode & used & !self.own.mask).map(|_| ())
    }

    /// 名前をたどって、`special` を作る (mknod)。
    ///
    /// # 契約
    /// - 拒む: 在るか、置けなければ `Refusal`、装置は置ける所でも `Refusal::NotPermitted` (特権が要る)
    /// - 後: 空のファイルか名前つきパイプかソケットの節。権限は `mode` から umask を外したもの @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing)
    pub fn make_node(&mut self, path: Path<'_>, special: Special, mode: u16) -> Answer<()> {
        let found = self.vacant_name(path)?;
        let mode = mode & (RIGHTS | SET_USER | SET_GROUP | STICKY) & !self.own.mask;
        match special {
            Special::File => self.fill(found, mode).map(|_| ()),
            Special::Fifo => self.tree.create(&self.rules, self.own, found, NewBody::Fifo, mode).map(|_| ()),
            Special::Socket => self.tree.create(&self.rules, self.own, found, NewBody::Socket, mode).map(|_| ()),
            Special::Device => {
                self.tree.permit(found.parent.node, self.own, WRITE)?;
                Err(Refusal::NotPermitted.into())
            }
        }
    }

}
