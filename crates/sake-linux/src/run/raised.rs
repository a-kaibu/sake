//! 端末の起こしたシグナルを配る。

use sake_files::store::Store;
use sake_files::{Aim, Raise, Raised};
use sake_linux_core::jobcontrol;

use super::Processes;
use super::table::{self, Run, Task};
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
                    members.iter().filter(|member| member.group == group && member.process != self.outer.process).map(|member| member.process).collect()
                }
            };
            for recipient in recipients {
                self.deliver_to(caller.as_deref_mut(), recipient, signal);
            }
        }
    }

    fn deliver_to(&mut self, caller: Option<&mut Task<M::Cpu>>, recipient: u32, signal: Signal) {
        let continues = signal == Signal::CONTINUE;
        let resumed = match caller {
            Some(task) if task.process.number() == recipient => {
                match task.signals.post(&mut task.process.handlers, signal, Cause::Kernel, Queue::Process) {
                    Sent::Ends | Sent::Passed | Sent::Full => {}
                }
                continues && task.process.job.resume()
            }
            Some(_) | None => {
                let Some(leader) = self.tasks.leader(recipient) else { return };
                let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(leader) else { return };
                let suspended = entry.run == Run::Suspended;
                // (子を待って止まっている親を終わらせるシグナルは、起きた後に届く)
                if !suspended || continues {
                    match entry.strand.signals.post(&mut held.handlers, signal, Cause::Kernel, Queue::Process) {
                        Sent::Ends | Sent::Passed | Sent::Full => {}
                    }
                }
                continues && held.job.resume()
            }
        };
        if resumed {
            self.tell_parent(None, recipient, jobcontrol::Change::Continued);
        }
    }
}
