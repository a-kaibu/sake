//! 端末の起こしたシグナルを配る。

use sake_files::store::Store;
use sake_files::{Aim, Raise, Raised};
use sake_linux_core::jobcontrol;

use super::Processes;
use super::table::{self, Task};
use crate::disk::Disk;
use crate::end::Signal;
use crate::machine::Machine;
use crate::signals::{Cause, Queue, Sent};

/// シグナルの番号。
const fn number(raise: Raise) -> u32 {
    match raise {
        Raise::Hangup => 1,
        Raise::Interrupt => 2,
        Raise::Quit => 3,
        Raise::Continue => 18,
        Raise::Suspend => 20,
        Raise::TtyInput => 21,
        Raise::TtyOutput => 22,
        Raise::Window => 28,
    }
}

impl<M: Machine> Processes<M> {
    /// 端末の起こしたシグナルを、相手のプロセスに残す。`caller` は表から外れている呼んだプロセス。
    ///
    /// # 契約
    /// - 後: グループの全員か、そのプロセスに残した。SIGCONT は止まったプロセスを進める @test(processes_behave_like_linux)
    pub(super) fn deliver_raised<S: Store>(&mut self, mut caller: Option<&mut Task<M::Cpu>>, disk: &mut Disk<S>) {
        for Raised { aim, signal } in disk.files.take_raised() {
            let Some(signal) = Signal::numbered(number(signal)) else { continue };
            let recipients = match aim {
                Aim::Process(process) => vec![process],
                Aim::Group(group) => {
                    let members = self.members_alive(caller.as_deref().map(|task| task.process.member()));
                    let mut inside = Vec::new();
                    for member in &members {
                        if member.group == group && member.process != self.outer.process {
                            inside.push(member.process);
                        }
                    }
                    inside
                }
            };
            for recipient in recipients {
                let own = match &caller {
                    Some(task) => task.process.number() == recipient,
                    None => false,
                };
                match &mut caller {
                    Some(task) if own => self.deliver_to_caller(task, signal),
                    Some(_) | None => self.deliver_to(recipient, signal),
                }
            }
        }
    }

    /// 表から外れている呼んだプロセスに `signal` を残す。
    fn deliver_to_caller(&mut self, task: &mut Task<M::Cpu>, signal: Signal) {
        match task.signals.post(&mut task.process.handlers, signal, Cause::Kernel, Queue::Process) {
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

    /// 表にあるプロセス `recipient` に `signal` を残す。
    fn deliver_to(&mut self, recipient: u32, signal: Signal) {
        let continues = signal == Signal::CONTINUE;
        if continues {
            self.trap_continued(recipient, None);
        }
        let Some(leader) = self.tasks.leader(recipient) else { return };
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(leader) else { return };
        match entry.strand.signals.post(&mut held.handlers, signal, Cause::Kernel, Queue::Process) {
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
