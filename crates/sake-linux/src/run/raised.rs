//! 端末と、`O_ASYNC` の開いたものの起こしたシグナルを配る。

use sake_files::store::Store;
use sake_files::{Aim, Raise, Raised, Waking};
use sake_linux_core::jobcontrol;

use super::Processes;
use super::table::{self, Task};
use crate::disk::Disk;
use crate::end::Signal;
use crate::machine::Machine;
use crate::signals::{Cause, Queue, Sent};

/// `SIGIO`。
const IO: u32 = 29;

/// 起きたことの番号・原因と、持ち主を決めた利用者 (端末のものは誰にでも届く)。
struct Wanted {
    signal: u32,
    cause: Cause,
    by: Option<u32>,
}

/// 端末のシグナル `number`。
const fn terminal(number: u32) -> Wanted {
    Wanted { signal: number, cause: Cause::Kernel, by: None }
}

/// `raise` の番号と原因。
fn wanted(raise: Raise) -> Wanted {
    match raise {
        Raise::Hangup => terminal(1),
        Raise::Interrupt => terminal(2),
        Raise::Quit => terminal(3),
        Raise::Continue => terminal(18),
        Raise::Suspend => terminal(20),
        Raise::TtyInput => terminal(21),
        Raise::TtyOutput => terminal(22),
        Raise::Window => terminal(28),
        // (番号を指さなければ、原因の欄の無い SIGIO。指せば、SIGIO でも POLL_* と si_band と si_fd)
        Raise::Ready { number: 0, by, .. } => Wanted { signal: IO, cause: Cause::Kernel, by: Some(by) },
        Raise::Ready { number, ready, fd, by } => {
            // (POLL_IN は POLLIN | POLLRDNORM、POLL_OUT は POLLOUT | POLLWRNORM | POLLWRBAND)
            let (code, band) = match ready {
                Waking::Input => (1, 0x41),
                Waking::Output => (2, 0x304),
            };
            Wanted { signal: number.into(), cause: Cause::Ready { code, band, fd }, by: Some(by) }
        }
    }
}

impl<M: Machine> Processes<M> {
    /// 起こしたシグナルを、相手のプロセスかスレッドに残す。`caller` は表から外れている呼んだプロセス。
    ///
    /// # 契約
    /// - 後: グループの全員か、そのプロセスかスレッドに残した。持ち主を決めた利用者が root でも相手の利用者でもなければ残さない。SIGCONT は止まったプロセスを進める @test(processes_behave_like_linux) @test(asynchronous_signals_match_linux)
    pub(super) fn deliver_raised<S: Store>(&mut self, mut caller: Option<&mut Task<M::Cpu>>, disk: &mut Disk<S>) {
        for Raised { aim, signal } in disk.files.take_raised() {
            let Wanted { signal, cause, by } = wanted(signal);
            let Some(signal) = Signal::numbered(signal) else { continue };
            let (recipients, queue) = match aim {
                Aim::Process(process) => (vec![process], Queue::Process),
                Aim::Thread(thread) => (vec![thread], Queue::Thread),
                Aim::Group(group) => {
                    let members = self.members_alive(caller.as_deref().map(|task| task.process.member()));
                    let mut inside = Vec::new();
                    for member in &members {
                        if member.group == group && member.process != self.outer.process {
                            inside.push(member.process);
                        }
                    }
                    (inside, Queue::Process)
                }
            };
            for recipient in recipients {
                let own = match &caller {
                    Some(task) if queue == Queue::Thread => task.thread == recipient,
                    Some(task) => task.process.number() == recipient,
                    None => false,
                };
                let sent = Arrival { signal, cause, queue, by };
                match &mut caller {
                    Some(task) if own => self.deliver_to_caller(task, sent),
                    Some(_) | None => self.deliver_to(recipient, sent),
                }
            }
        }
    }

    /// 表から外れている呼んだプロセスに `arrival` を残す。
    fn deliver_to_caller(&mut self, task: &mut Task<M::Cpu>, arrival: Arrival) {
        let Arrival { signal, cause, queue, by } = arrival;
        if !permitted(by, task.process.identity(&task.own).user.number()) {
            return;
        }
        match task.signals.post(&mut task.process.handlers, signal, cause, queue) {
            Sent::Ends | Sent::Passed | Sent::Full => {}
        }
        if signal == Signal::CONTINUE {
            let number = task.process.number();
            self.trap_continued(number, Some(task));
        }
        if signal == Signal::CONTINUE && task.process.job.resume() {
            let number = task.process.number();
            self.tell_parent(None, number, jobcontrol::Change::Continued);
        }
    }

    /// 表にある、プロセスかスレッド `recipient` に `arrival` を残す。
    fn deliver_to(&mut self, recipient: u32, arrival: Arrival) {
        let Arrival { signal, cause, queue, by } = arrival;
        let continues = signal == Signal::CONTINUE;
        if continues {
            self.trap_continued(recipient, None);
        }
        let thread = match queue {
            Queue::Thread => Some(recipient),
            Queue::Process => self.tasks.leader(recipient),
        };
        let Some(thread) = thread else { return };
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return };
        if !permitted(by, held.identity(&entry.strand.own).user.number()) {
            return;
        }
        match entry.strand.signals.post(&mut held.handlers, signal, cause, queue) {
            Sent::Ends | Sent::Passed | Sent::Full => {}
        }
        let mut resumed = false;
        if continues {
            resumed = held.job.resume();
        }
        if resumed {
            self.tell_parent(None, recipient, jobcontrol::Change::Continued);
        }
    }
}

/// 一つの相手に残すもの。
#[derive(Clone, Copy)]
struct Arrival {
    signal: Signal,
    cause: Cause,
    queue: Queue,
    by: Option<u32>,
}

/// 持ち主を決めた利用者 `by` が、利用者 `user` のものに送れるか (`sigio_perm`)。
const fn permitted(by: Option<u32>, user: u32) -> bool {
    match by {
        Some(by) => by == 0 || by == user,
        None => true,
    }
}
