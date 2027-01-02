//! 開くと閉じる。

use crate::{Answer, Failure, Files, Manner, Refusal};
use crate::name::whole;
use crate::notice::Change;
use crate::path::Path;
use crate::program::Program;
use crate::store::Store;
use crate::table::{Access, Opened, Status, Target};
use crate::shown::Device;
use crate::tree::{Body, End, Found, GROUP_RUN, Last, named, NewBody, NodeId, Reached, RIGHTS, SET_GROUP, SET_USER, STICKY};

use super::{Create, LastLink, Open, stored};

impl<S: Store> Files<S> {
    /// 外の口 (端末など) を、空いている記述子 `fd` に開く。
    ///
    /// # 契約
    /// - 拒む: `fd` が使えない番号か、開いていれば `Refusal::BadDescriptor`
    /// - 後: `fd` が、OS の層の付けた番号 `outside` を指す @test(every_case_answers_as_macos_did)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, u32, Access) -> Result<(), Failure>)]
    pub fn attach(&mut self, fd: i32, outside: u32, access: Access) -> Answer<()> {
        if !self.table.is_number(fd) || self.table.is_open(fd) {
            return Err(Refusal::BadDescriptor.into());
        }
        self.table.open(fd, Target::Outside(outside), Opened { access, status: Status::NONE, written: false, kept: 0 }, false).map(|_| ())
    }

    /// 名前のものを開く。
    ///
    /// # 契約
    /// - 拒む: 名前・権限・種類・大きさ・開き方・記述子の数が許さなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 空いていた最も小さい記述子が、始まりの位置で開いたものを指す @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 記述子の空きを名前より先に確かめる @test(every_case_answers_as_macos_did)
    #[flux_rs::spec(fn(&mut Self, Path, Open) -> Result<i32, Failure>)]
    pub fn open(&mut self, path: Path<'_>, how: Open) -> Answer<i32> {
        let fd = match self.rules.manner {
            Manner::Xnu => self.table.lowest(0),
            Manner::Linux => Ok(0),
        }?;
        if how.directory && how.create != Create::No {
            return Err(Refusal::Invalid.into());
        }
        let fd = match self.rules.manner {
            Manner::Xnu => fd,
            Manner::Linux => {
                whole(&self.rules, path.name)?;
                self.table.lowest(0)?
            }
        };
        let follow = how.link == LastLink::Follow;
        let end = match (self.rules.manner, how.create) {
            (_, Create::No) | (Manner::Xnu, Create::Missing(_)) => if follow { End::Follow } else { End::Keep },
            (Manner::Linux, Create::Missing(_)) if follow => End::Create,
            (Manner::Linux, Create::Missing(_) | Create::New(_)) => End::New,
            (Manner::Xnu, Create::New(_)) => End::Keep,
        };
        let found = match self.find(path, end) {
            Err(Failure::Unnamed(what)) => {
                return if matches!(how.create, Create::New(_)) { Err(Refusal::Exists.into()) } else { self.reopen(what, how) };
            }
            found => found?,
        };
        let (parent, last, existed) = (found.parent, found.last.clone(), found.node.is_some());
        let (spot, written) = match (found.node, how.create) {
            (Some(_), Create::New(_)) => return Err(Refusal::Exists.into()),
            (Some(spot), Create::No | Create::Missing(_)) => {
                let id = spot.node;
                self.openable_through(spot, how)?;
                // (内容を捨てる前の大きさで断る)
                if let Some(largest) = how.largest
                    && self.tree.node(id)?.body == Body::File
                    && self.show(id)?.size > largest
                {
                    return Err(Refusal::Overflow.into());
                }
                (spot, how.truncate)
            }
            (None, Create::Missing(mode) | Create::New(mode)) if !found.slash => {
                (parent.at(self.fill(found, mode)?), false)
            }
            (None, _) => return Err(Refusal::NoEntry.into()),
        };
        let id = spot.node;
        let named = how.access == Access::Path;
        if !named && self.tree.node(id)?.body == Body::Socket {
            return Err(Refusal::NothingThere.into());
        }
        let target = if !named && self.tree.node(id)?.body == Body::Fifo {
            // (待たずに書く向きに開くには、読む側が要る)
            if how.access == Access::Write && how.status.has(Status::NONBLOCK) && !self.table.is_read(id) {
                return Err(Refusal::NothingThere.into());
            }
            self.table.join(id, how.access, self.tree.now())?
        } else {
            match self.tree.node(id)?.body {
                Body::Device(Device::Ptmx) if !named => self.new_terminal(id)?,
                Body::Device(Device::Tty) if !named => self.join_controlling(id)?,
                Body::Device(Device::Terminal(number)) if !named => self.join_terminal(id, number)?,
                Body::File | Body::Directory(_) | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => Target::Node(id),
            }
        };
        self.tree.hold(id);
        let description = self.table.open(fd, target, Opened { access: how.access, status: how.status, written, kept: how.kept }, how.close_on_exec)?;
        self.tree.mounts.opened(description, spot.mount);
        // (`/proc/<番号>/fd` は Linux だけにある)
        // (名前空間の記述子は、引いた名前でなく名前空間を指す)
        if self.rules.manner == Manner::Linux && !self.tree.is_directory(id)? && !matches!(self.tree.node(id)?.body, Body::Namespace(_)) {
            let reference = match last {
                Last::Named(name) => Program { node: spot, parent, name, gone: false },
                Last::Program(program) | Last::Opened(program) => program,
                Last::Here | Last::Up | Last::Root | Last::Long(_) | Last::Unusable => return Err(Failure::Broken("名前の無い所にファイルがある")),
            };
            self.tree.opened(description, reference);
        }
        // (Linux は、開いた知らせの後で内容を捨てる)
        let emptied = how.truncate && existed && self.tree.node(id)?.body == Body::File;
        if !named {
            self.opening_told(fd, id, emptied)?;
        } else if emptied {
            let reached = self.reach_open(fd, id)?;
            self.cut(&reached, 0)?;
        }
        Ok(fd)
    }

    /// 開いたことを知らせ、`emptied` なら内容を捨てる。
    fn opening_told(&mut self, fd: i32, id: NodeId, emptied: bool) -> Answer<()> {
        let reached = self.reach_open(fd, id)?;
        self.tree.tell(&reached, Change::Opened)?;
        if emptied { self.cut(&reached, 0) } else { Ok(()) }
    }

    /// 内容の変わるファイルから、実行すると持ち主やグループになる印を外す (Linux)。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: Linux なら set-user-ID は無く、set-group-ID は、グループの実行の権限か別のグループのものなら無い @test(resizing_to_the_same_length_matches_linux)
    pub(crate) fn disown(&mut self, id: NodeId) -> Answer<()> {
        let node = self.tree.node(id)?;
        let (mode, foreign) = (node.mode, node.owner.group != self.own.identity.group);
        let group = if mode & GROUP_RUN != 0 || foreign { SET_GROUP } else { 0 };
        let kept = mode & !(SET_USER | group);
        if self.rules.manner == Manner::Linux && kept != mode { self.tree.strip(id, kept) } else { Ok(()) }
    }

    /// ファイルの長さを変える。
    #[flux_rs::spec(fn(&mut Self, &Reached, u64) -> Result<(), Failure>)]
    pub(crate) fn cut(&mut self, reached: &Reached, size: u64) -> Answer<()> {
        let id = reached.node;
        self.disown(id)?;
        self.store.resize(id.content(), size).map_err(stored)?;
        self.tree.modified(reached)
    }

    /// 名前の導いた、何も無い所に空のファイルを作る。
    pub(crate) fn fill(&mut self, at: Found, mode: u16) -> Answer<NodeId> {
        let (parent, last) = (at.parent, at.last.clone());
        let used = match self.rules.manner {
            Manner::Xnu => RIGHTS,
            Manner::Linux => RIGHTS | SET_USER | SET_GROUP | STICKY,
        };
        let id = self.tree.create(&self.rules, self.own, at, NewBody::File, mode & used & !self.own.mask)?;
        if let Err(error) = self.store.create(id.content()) {
            self.tree.unname(parent.node, &named(last, Refusal::Exists)?, self.rules.reading)?;
            return Err(stored(error));
        }
        Ok(id)
    }

    /// 使われなくなったファイルの内容を捨てる。
    pub(crate) fn discard(&mut self, freed: Option<NodeId>) -> Answer<()> {
        match freed {
            Some(id) => self.store.remove(id.content()).map_err(stored),
            None => Ok(()),
        }
    }

    /// 記述子を閉じる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 番号は空く。名前も使うものも無くなったファイルは消える @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn close(&mut self, fd: i32) -> Answer<()> {
        match self.table.close(fd)? {
            Some(ended) => self.ended(ended),
            None => Ok(()),
        }
    }

    /// 持つものの無くなった開いたものを片付ける。
    pub(crate) fn ended(&mut self, (description, target, access): (u64, Target, Access)) -> Answer<()> {
        if let Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } = target
            && access != Access::Path
        {
            let reached = self.tree.reached_open(description, id)?;
            self.tree.tell(&reached, Change::Closed { wrote: access.writes() })?;
        }
        for freed in self.tree.closed(description)? {
            self.discard(Some(freed))?;
        }
        if let Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } = target {
            self.tree.look(id)?;
            let freed = self.tree.release(id)?;
            self.discard(freed)?;
        }
        self.discard_released()?;
        self.sweep()
    }

    /// 閉じたソケットの名前の節と、元側を閉じた端末の名前を放す。
    pub(crate) fn discard_released(&mut self) -> Answer<()> {
        self.discard_unplugged()?;
        self.discard_orphaned()?;
        for id in self.table.take_released() {
            let freed = self.tree.release(id)?;
            self.discard(freed)?;
        }
        Ok(())
    }

    /// 開いている記述子を全て閉じる (プロセスの終わり)。
    ///
    /// # 契約
    /// - 拒む: 閉じたファイルの内容を捨てられなければ `Refusal::Io`
    /// - 後: 開いている記述子は無い @test(sake-files processes::tests::processes_share_what_was_open)
    /// - 失敗: 変えうる self.table, self.tree — 途中まで閉じて止まる
    pub fn close_all(&mut self) -> Answer<()> {
        for fd in self.open_between(0..=i32::MAX) {
            self.close(fd)?;
        }
        Ok(())
    }

    /// 番号が `numbers` の中の開いている記述子の全て。
    ///
    /// # 契約
    /// - 後: 小さい順の番号 @test(files_match_linux)
    #[must_use]
    pub fn open_between(&self, numbers: core::ops::RangeInclusive<i32>) -> Vec<i32> {
        self.table.between(*numbers.start(), *numbers.end())
    }
}
