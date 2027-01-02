//! seccomp の通知: 呼んだスレッドを答えが来るまで待たせ、記述子を置き、列を後始末する。

use sake_files::store::Store;
use sake_files::{Failure, Listening, Refusal};
use sake_linux_core::seccomp::{Data, Queue, Reply};

use super::options::{Memories, Step};
use super::{Processes, failure};
use crate::calls::{Injecting, Interruption, Request};
use crate::disk::Disk;
use crate::end::{Case, End, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::mman::Waits;
use crate::run::table::{Pending, Task};

/// 答えを待つ呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Awaiting {
    /// 通知の記述子の番号。
    listener: u64,
    /// 知らせの番号。
    id: u64,
}

/// 列の様子をファイルの層の形にする。
pub(crate) fn listening(queue: &Queue) -> Listening {
    let (read, write) = queue.ready();
    Listening { read, write, hung: queue.hung() }
}

/// 答えを待つ呼び出しの待ち。
const WAITING: Waits = Waits { case: Case::EndlessNotification, done: 0, until: None, input: false, opened: None, queued: 0, reading: None };

impl<M: Machine> Processes<M> {
    /// 呼び出し `request` の知らせを `listener` の列に置き、呼んだスレッドを待たせる。
    pub(super) fn post_notice<S: Store>(&mut self, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, listener: u64, data: Data, request: Request) -> Result<Step, End> {
        let queue = self.listeners.get_mut(listener).ok_or_else(|| state("通知の列が無い"))?;
        let id = queue.post(task.thread, data);
        task.own.awaiting = Some(Awaiting { listener, id });
        disk.files.listener_ready(listener, listening(queue));
        Ok(Step::Block(Pending { request, waits: WAITING }))
    }

    /// 答えを待つ呼び出し `request` を進める。呼び出しをそのまま行えと答えたら `None`。
    ///
    /// # 契約
    /// - 後: 記述子が閉じれば ENOSYS、答えがあればその値、中断するシグナルがあれば知らせを取り下げて呼び出しをやり直す
    ///   @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる self, task — 途中まで処理して止まる (実行は終わる)
    pub(super) fn awaited<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, Awaiting { listener, id }: Awaiting, request: Request) -> Result<Option<Step>, End> {
        if !disk.files.listener_alive(listener) {
            self.listeners.close(listener);
            task.own.awaiting = None;
            return Self::answer(memories, task, failure(Errno::NoCall)).map(Some);
        }
        let queue = self.listeners.get_mut(listener).ok_or_else(|| state("通知の列が無い"))?;
        if let Some(reply) = queue.answered(id) {
            queue.withdraw(id);
            task.own.awaiting = None;
            disk.files.listener_ready(listener, listening(queue));
            return match reply {
                Reply::Returns(value) => Self::answer(memories, task, value).map(Some),
                Reply::Continues => Ok(None),
            };
        }
        let killable = queue.waits_killably(id);
        if let Some(restarts) = task.signals.interrupting(&task.process.handlers)
            && (!killable || task.signals.killed(&task.process.handlers))
        {
            queue.withdraw(id);
            task.own.awaiting = None;
            disk.files.listener_ready(listener, listening(queue));
            return Self::interrupted(memories, task, restarts, Interruption::Restartable).map(Some);
        }
        Ok(Some(Step::Block(Pending { request, waits: WAITING })))
    }

    /// `SECCOMP_IOCTL_NOTIF_ADDFD`。呼んだ側の記述子の開いたものを、知らせを出したスレッドのプロセスの表に置き、置いた番号か errno を返す。
    ///
    /// # 契約
    /// - 後: 空きが無ければ EMFILE、番号でなければ EBADF。SEND なら置いた番号が呼び出しの答え @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる self, disk — 途中まで処理して止まる (実行は終わる)
    pub(super) fn inject<S: Store>(&mut self, disk: &mut Disk<S>, Injecting { listener, adding }: Injecting) -> Result<u64, End> {
        let thread = self.listeners.get_mut(listener).ok_or_else(|| state("通知の列が無い"))?.sent(adding.id).map_err(|_| state("受け取った知らせが無い"))?;
        let target = self.tasks.thread(thread).ok_or_else(|| state("知らせを出したスレッドが無い"))?.0.number();
        let at = adding.at.map(u32::cast_signed);
        let lent = disk.files.borrow_out(adding.source.cast_signed()).map_err(|_| state("渡す記述子が無い"))?;
        let own = disk.files.current_process();
        disk.files.switch(sake_files::Process(target)).map_err(|_| state("記述子の表が無い"))?;
        let placed = disk.files.place(lent, at, adding.close_on_exec);
        disk.files.switch(own).map_err(|_| state("記述子の表が無い"))?;
        let fd = match placed {
            Ok(fd) => u64::from(fd.cast_unsigned()),
            Err(Failure::Refused(Refusal::TooManyOpen)) => return Ok(failure(Errno::TooManyOpen)),
            Err(Failure::Refused(Refusal::BadDescriptor)) => return Ok(failure(Errno::BadDescriptor)),
            Err(_) => return Err(state("記述子を置けない")),
        };
        if adding.replies {
            let queue = self.listeners.get_mut(listener).ok_or_else(|| state("通知の列が無い"))?;
            queue.answer(adding.id, Reply::Returns(fd)).map_err(|_| state("答えられない知らせ"))?;
            disk.files.listener_ready(listener, listening(queue));
        }
        Ok(fd)
    }

    /// スレッドが終わった後の通知の列: 閉じた記述子の列を捨て、終わったスレッドの知らせを取り除き、濾過を持つスレッドが居なければ切れたと示す。
    pub(super) fn settle_listeners<S: Store>(&mut self, disk: &mut Disk<S>) {
        for listener in self.listeners.numbers().collect::<Vec<_>>() {
            if !disk.files.listener_alive(listener) {
                self.listeners.close(listener);
                continue;
            }
            let held = self.tasks.holds_listener(listener);
            let Some(queue) = self.listeners.get_mut(listener) else { continue };
            queue.retain(|thread, id| self.tasks.thread(thread).is_some_and(|(_, entry)| entry.strand.own.awaiting == Some(Awaiting { listener, id })));
            if !held {
                queue.orphan();
            }
            disk.files.listener_ready(listener, listening(queue));
        }
    }
}
