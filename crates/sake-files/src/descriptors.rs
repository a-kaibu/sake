//! `/proc/<番号>/fd`: プロセスの記述子を指すリンクの並びと、そのリンクを通した開き直し。
//!
//! 並びは記述子の表から作る。表が変わったら、次に名前をたどるか列挙するときに作り直す ([`Files::settle_descriptors`])。

use sake_num::{Absent, OrAbsent as _};
use crate::open::Open;
use crate::processes::Process;
use crate::store::Store;
use crate::table::{Access, Opened, Target};
use crate::{Answer, Case, Failure, Files, Identity, Refusal};

/// 名前の無い、開いた先。`/proc/<番号>/fd` のリンクだけが指せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unnamed {
    /// ゲストの作ったパイプ。
    Pipe(u64),
    /// ゲストの作ったソケット。
    Socket(u64),
    /// 数を数える口。
    Counter,
    /// 時刻の口。
    Alarm,
    /// シグナルの口。
    Signals,
    /// epoll。
    Watcher,
    /// ファイルの見張り。
    Notifier,
    /// 利用者とカーネルが分け合う輪 (io_uring)。
    Ring(u64),
    /// プロセスを指す記述子。
    Process,
    /// seccomp の通知の記述子。
    Listener,
    /// 端末などの外の口。
    Outside {
        /// OS の層が付けた番号。
        number: u32,
        /// 指していた記述子の開いた向き。
        access: Access,
    },
}

/// パイプと外の口の持ち主が、自分にしてよいこと (パイプの権限は 0600)。
const OWNER_READ: u16 = 0o400;
const OWNER_WRITE: u16 = 0o200;
/// ソケットの権限 (誰でも何でも)。
const EVERY_RIGHT: u16 = 0o777;

impl<S: Store> Files<S> {
    /// 記述子の表が変わっていれば、全ての `fd` のディレクトリを作り直す。
    pub(crate) fn settle_descriptors(&mut self) -> Answer<()> {
        let changes = self.table.changes();
        if self.tree.settled(changes) {
            return Ok(());
        }
        for process in self.tree.descriptor_processes() {
            // (終わったプロセスには記述子が無く、Linux はそのディレクトリを根の利用者のものにする)
            let (owner, list) = if process == self.tree.process() {
                (self.own.identity, self.table.held()?)
            } else if let Some((own, descriptors)) = self.others.get(&process) {
                (own.identity, self.table.held_by(descriptors)?)
            } else {
                (Identity { user: 0, group: 0 }, Vec::new())
            };
            self.tree.fill_descriptors(&self.rules, process, owner, &list)?;
        }
        self.tree.settle(changes);
        Ok(())
    }

    /// プロセス `process` の記述子の数。
    pub(crate) fn descriptor_count(&self, process: Process) -> usize {
        if process == self.tree.process() { self.table.count() } else { self.others.get(&process).map(|(_, descriptors)| descriptors.count()).absent(Absent::NotFound, 0) }
    }

    /// `/proc/<番号>/fd` のリンクを通して、名前の無いものをもう一度開く。
    ///
    /// # 契約
    /// - 拒む: ディレクトリを頼めば `Refusal::NotDirectory`、権限が無ければ `Refusal::Denied`、パイプを両方の向きに開くのと、外の口を指していた記述子に無い向きは `Failure::Unmeasured`
    /// - 後: 同じパイプか外の口を指す、新しい開いたもの @test(processes_behave_like_linux)
    pub(crate) fn reopen(&mut self, what: Unnamed, how: Open) -> Answer<i32> {
        if how.directory {
            return Err(Refusal::NotDirectory.into());
        }
        // (名前の無いものの指す所だけを開くのは、確かめていない使い方)
        if how.access == Access::Path {
            return Err(Failure::Unmeasured(Case::Processes));
        }
        let target = match what {
            Unnamed::Pipe(id) => {
                self.permit_unnamed(what, if how.access.writes() { OWNER_WRITE } else { OWNER_READ })?;
                match how.access {
                    Access::Read => Target::PipeRead(id),
                    Access::Write => Target::PipeWrite(id),
                    Access::ReadWrite | Access::Path => return Err(Failure::Unmeasured(Case::Processes)),
                }
            }
            // (ソケットと輪は `/proc` からは開けない)
            Unnamed::Socket(_) | Unnamed::Ring(_) => return Err(Refusal::NothingThere.into()),
            // (Linux の数を数える口の節は root の持ち物で、他の利用者は開く権限が無い)
            // (どちらも Linux の anon_inode)
            Unnamed::Counter | Unnamed::Alarm | Unnamed::Signals | Unnamed::Watcher | Unnamed::Notifier | Unnamed::Process | Unnamed::Listener => {
                self.permit_unnamed(what, OWNER_READ)?;
                return Err(Refusal::Denied.into());
            }
            Unnamed::Outside { number, access } => {
                if (how.access.reads() && !access.reads()) || (how.access.writes() && !access.writes()) {
                    return Err(Failure::Unmeasured(Case::Outside));
                }
                Target::Outside(number)
            }
        };
        let fd = self.table.lowest(0)?;
        self.table.open(fd, target, Opened { access: how.access, status: how.status, written: false, kept: how.kept }, how.close_on_exec)?;
        self.table.recount(target);
        Ok(fd)
    }

    /// 名前の無いものに `want` の全てをしてよいか。
    pub(crate) fn permit_unnamed(&self, what: Unnamed, want: u16) -> Answer<()> {
        let Identity { user, .. } = self.own.identity;
        if user == 0 {
            return Err(Failure::Unmeasured(Case::Superuser));
        }
        let mode = match what {
            Unnamed::Pipe(id) => self.table.pipe_mode(id)?,
            Unnamed::Outside { .. } | Unnamed::Ring(_) => OWNER_READ | OWNER_WRITE,
            Unnamed::Socket(_) => EVERY_RIGHT,
            Unnamed::Counter | Unnamed::Alarm | Unnamed::Signals | Unnamed::Watcher | Unnamed::Notifier | Unnamed::Process | Unnamed::Listener => 0,
        };
        if mode & want == want { Ok(()) } else { Err(Refusal::Denied.into()) }
    }
}
