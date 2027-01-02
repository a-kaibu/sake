//! 位置と大きさ。

use sake_num::{Absent, len64, OrAbsent as _};

use crate::{Answer, Case, Failure, Files, Manner, Refusal};
use crate::shown::Stat;
use crate::store::{Side, Store};
use crate::table::Target;
use crate::tree::{Body, Magic, NodeId, Origin, Told};

use super::{Allocation, DESCRIPTOR_LINK, Part, place, sought, stored, Whence};

/// sysfs の値のファイルの大きさ。中身の長さによらず一ページ。
const ATTRIBUTE_SIZE: u64 = 4096;

impl<S: Store> Files<S> {
    /// 木の中のものの `stat`。
    pub(crate) fn show(&self, id: NodeId) -> Answer<Stat> {
        let (size, held) = match self.tree.node(id)?.body {
            Body::File => (self.store.size(id.content()).map_err(stored)?, self.store.held(id.content()).map_err(stored)?),
            Body::Directory(_) | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => (0, 0),
        };
        let mut stat = self.tree.stat(&self.rules, id, size, held)?;
        // (記述子のリンクの大きさはいつも 64、`fd` のディレクトリの大きさは記述子の数)
        let node = self.tree.node(id)?;
        if matches!(node.body, Body::Magic(Magic::Descriptor(_))) {
            stat.size = DESCRIPTOR_LINK;
        } else if node.origin == Origin::System && matches!(node.body, Body::Told(..)) {
            stat.size = ATTRIBUTE_SIZE;
        } else if let Origin::Descriptors(process) = node.origin {
            stat.size = len64(self.descriptor_count(process));
        }
        Ok(stat)
    }

    /// 木の中のものの終わりの位置。
    pub(super) fn end(&self, id: NodeId) -> Answer<i64> {
        i64::try_from(self.show(id)?.size).map_err(|_| Refusal::Overflow.into())
    }

    /// 今の位置を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、行けない所なら `Refusal`
    /// - 後: 新しい位置 @test(every_case_answers_as_macos_did)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, i64, Whence) -> Result<i64, Failure>)]
    pub fn seek(&mut self, fd: i32, offset: i64, whence: Whence) -> Answer<i64> {
        let description = self.table.description(fd)?;
        // (数を数える口と epoll の位置は、どう動かしても 0)
        if let Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) = description.target {
            return Ok(0);
        }
        let id = self.seekable(description.target)?;
        if let Body::Namespace(_) = self.tree.node(id)?.body {
            return Err(Refusal::NotSeekable.into());
        }
        // (装置の位置はいつも 0)
        if let Body::Device(_) = self.tree.node(id)?.body {
            return Ok(0);
        }
        // (様子の一行は Linux の seq_file で、終わりからは数えられない)
        if let Body::Told(Told::Name(_) | Told::Status(_) | Told::Report(_) | Told::Mounts(..) | Told::Maps(_) | Told::Smaps(_) | Told::CoreFilter(_) | Told::Locks | Told::Identifier(_) | Told::Descriptor(..) | Told::Listed(_) | Told::Paging | Told::Sizes(_) | Told::Limits(_) | Told::Personality(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::IdMap(..) | Told::TimeOffsets(_) | Told::Fixed(_) | Told::AddressSpace(_)) = self.tree.node(id)?.body
            && !matches!(whence, Whence::Start | Whence::Current)
        {
            return Err(Refusal::Invalid.into());
        }
        let size = self.end(id)?;
        let directory = self.tree.is_directory(id)?;
        let hole = if directory { None } else { Some(size) };
        let to = match (self.rules.manner, whence) {
            (Manner::Linux, Whence::End | Whence::Hole | Whence::Data) if directory => Err(Refusal::Invalid),
            (Manner::Linux, Whence::Hole) => self.searched(id, offset, size, Side::Gap)?.ok_or(Refusal::NothingThere),
            (Manner::Linux, Whence::Data) => self.searched(id, offset, size, Side::Data)?.ok_or(Refusal::NothingThere),
            (Manner::Xnu | Manner::Linux, _) => sought(description.offset, size, hole, offset, whence),
        };
        let to = match (self.rules.manner, to) {
            (Manner::Linux, Err(Refusal::Overflow)) => Err(Refusal::Invalid),
            (Manner::Xnu | Manner::Linux, to) => to,
        }?;
        self.table.description_mut(fd)?.offset = to;
        Ok(to)
    }

    /// `offset` から後の、最初の `side` の位置 (Linux)。終わりは隙間とみなす。
    pub(super) fn searched(&self, id: NodeId, offset: i64, size: i64, side: Side) -> Answer<Option<i64>> {
        if !(0..size).contains(&offset) {
            return Ok(None);
        }
        let found = self.store.next(id.content(), place(offset)?, side).map_err(stored)?.and_then(|at| i64::try_from(at).ok());
        Ok(match side {
            Side::Data => found,
            Side::Gap => Some(found.absent(Absent::PastEnd, size)),
        })
    }

    /// 名前つきパイプの相手が、居るか、開いた後に一度でも来たか。他の記述子は常に真。待って開くのは OS の層。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 偽なら、開くのを待つ @test(processes_behave_like_linux)
    pub fn partnered(&self, fd: i32) -> Answer<bool> {
        self.table.partnered(fd)
    }

    /// パイプか名前つきパイプを指す記述子なら、入っているバイト数。
    ///
    /// # 契約
    /// - 後: 他の記述子 (開いていないものも) は `None` @test(processes_behave_like_linux)
    #[must_use]
    pub fn queued(&self, fd: i32) -> Option<usize> {
        self.table.queued(fd)
    }

    /// 開いたファイルの長さを変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、負の長さか、書けないか、ファイルでなければ `Refusal::Invalid`
    /// - 後: 長さは `size` で、伸びた所は 0 @test(every_case_answers_as_macos_did)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 負の長さを、記述子より先に断る @test(every_case_answers_as_macos_did)
    #[flux_rs::spec(fn(&mut Self, i32, i64) -> Result<(), Failure>)]
    pub fn resize_open(&mut self, fd: i32, size: i64) -> Answer<()> {
        let size = place(size)?;
        let description = self.table.description(fd)?;
        match description.target {
            Target::Node(id) if description.opened.access.writes() && self.tree.node(id)?.body == Body::File => {
                self.within_growth(id, size)?;
                let reached = self.reach_open(fd, id)?;
                self.cut(&reached, size)
            }
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::Invalid.into()),
            Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => Err(self.outside(Refusal::Invalid)),
        }
    }

    /// ファイルの塊を取っておくか、穴を空ける (fallocate(2))。
    ///
    /// # 契約
    /// - 拒む: 位置が負か長さが 0 以下なら `Refusal::Invalid`、扱わない組の旗なら `Refusal::NotSupported` か `Refusal::Invalid`、
    ///   書けなければ `Refusal::BadDescriptor`、パイプなら `Refusal::NotSeekable`、装置なら `Refusal::NoDevice`、
    ///   終わりが表せなければ `Refusal::FileTooLarge`、空きが足りなければ `Refusal::NoSpace`
    /// - 後: 穴を空ければ範囲は 0。そうでなければ範囲の塊を取っておき、長さを保つ旗が無ければ長さは範囲の終わり以上 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32, u32, Part) -> Result<(), Failure>)]
    pub fn allocate(&mut self, fd: i32, mode: u32, Part { offset, length }: Part) -> Answer<()> {
        if offset < 0 || length <= 0 {
            return Err(Refusal::Invalid.into());
        }
        match Allocation::known(mode) {
            Ok(()) => {}
            Err(refusal) => return Err(refusal.into()),
        }
        let description = self.table.description(fd)?;
        if !description.opened.access.writes() {
            return Err(Refusal::BadDescriptor.into());
        }
        let id = match description.target {
            Target::Node(id) => id,
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Terminal { .. } => return Err(Refusal::NotSeekable.into()),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => return Err(Refusal::NoDevice.into()),
            Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => return Err(self.outside(Refusal::NotSeekable)),
        };
        if self.tree.node(id)?.body != Body::File {
            return Err(Refusal::NoDevice.into());
        }
        let end = offset.checked_add(length).ok_or(Refusal::FileTooLarge)?;
        let allocation = Allocation::of(mode)?;
        let (at, end) = (place(offset)?, place(end)?);
        match allocation {
            Allocation::Reserve { grow } => {
                // (長さを保つ取り置きは、上限より先でもできる)
                if grow {
                    self.within_growth(id, end)?;
                }
                self.store.reserve(id.content(), at..end, grow)
            }
            Allocation::Punch => self.store.punch(id.content(), at..end),
        }
        .map_err(stored)?;
        self.disown(id)?;
        let reached = self.reach_open(fd, id)?;
        self.tree.modified(&reached)
    }

    /// ファイル `id` の長さを `size` にすることを、上限が許すか。縮めるのと同じ長さは、上限より上でも許す。
    pub(crate) fn within_growth(&self, id: NodeId, size: u64) -> Answer<()> {
        if size > self.store.size(id.content()).map_err(stored)? { self.within_size_limit(size) } else { Ok(()) }
    }

    /// 外の口への、ファイルにだけできる操作の断り方。
    pub(super) const fn outside(&self, piped: Refusal) -> Failure {
        match self.rules.manner {
            Manner::Xnu => Failure::Unmeasured(Case::Outside),
            Manner::Linux => Failure::Refused(piped),
        }
    }

    /// 位置を決めた読み書きの、向きより先に確かめること (Linux)。
    pub(super) fn located(&self, fd: i32, offset: i64) -> Answer<()> {
        if self.rules.manner == Manner::Linux {
            place(offset)?;
            self.seekable(self.table.description(fd)?.target)?;
        }
        Ok(())
    }

    /// 書ける、位置を持つもの。
    pub(super) fn writable(&self, fd: i32) -> Answer<NodeId> {
        let description = self.table.description(fd)?;
        if description.opened.access.writes() { self.seekable(description.target) } else { Err(Refusal::BadDescriptor.into()) }
    }

    /// 今の位置。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`
    /// - 後: 次に読み書きする位置 @test(files_match_linux)
    pub fn position(&self, fd: i32) -> Answer<i64> {
        let description = self.table.description(fd)?;
        self.seekable(description.target)?;
        Ok(description.offset)
    }

    /// 位置を持つ、木の中のもの。
    pub(super) const fn seekable(&self, target: Target) -> Answer<NodeId> {
        match target {
            Target::Node(id) => Ok(id),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Failure::Refused(Refusal::NotSeekable)),
            Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) => Err(self.outside(Refusal::NotSeekable)),
        }
    }

    /// 記述子の指す外の口の番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 外の口なら OS の層の付けた番号、他は `None` @test(files_match_linux)
    pub fn beyond(&self, fd: i32) -> Answer<Option<u32>> {
        match self.table.description(fd)?.target {
            Target::Outside(outside) => Ok(Some(outside)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Ok(None),
        }
    }

    /// 頼まれた内容を一つも読めなかった書き込みが、ファイルに残すもの (Linux は、内容を読む前に印と時刻を変える)。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、書けない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`
    /// - 後: 書いたときと同じに、実行すると持ち主になる印が外れ、変えた時刻が今になる。内容と位置は変わらない @test(writing_from_nowhere_matches_linux)
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn write_nothing(&mut self, fd: i32) -> Answer<()> {
        let id = self.writable(fd)?;
        self.disown(id)?;
        self.tree.stamp_written(id)
    }
}
