//! 優先度、使用量、ジョブ、シグナルを送る呼び出し。

use super::table;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_mem::guest::len64;
use sake_files::store::Store;
use crate::abi::Abi;
use crate::calls::{JobCall, Sending};
use crate::disk::Disk;
use crate::groups::{self, Member, Recipient};
use sake_linux_core::jobcontrol;
use sake_linux_core::system::{System, Usage, Words};
use sake_process::space::PAGE_BYTES;
use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::ioprio::IoPriority;
use sake_linux_core::schedule::self;
use crate::end::{Case, End, Signal};
use crate::machine::Machine;
use crate::mman::MACHINE_MEMORY;
use crate::errno::Errno;
use crate::signals::{Cause, Queue};
use super::options::Memories;
use crate::run::table::{Run, Slot, Task};
use super::{unsendable, Processes, failure, broken};

impl<M: Machine> Processes<M> {
    /// 全てのプロセスの、nice 値の判断に要るもの。終わって受け取られていないものも入る。`task` は表から外れている呼んだプロセス。
    pub(super) fn holders(&self, task: &Task<M::Cpu>) -> Vec<Holder> {
        let pid = task.process.number();
        let mut holders = vec![task.process.holder(task.thread, &task.own)];
        for thread in self.tasks.siblings(pid) {
            if let Some(entry) = self.tasks.sibling(pid, thread) {
                holders.push(task.process.holder(thread, &entry.strand.own));
            }
        }
        self.tasks.hold(&mut holders);
        holders.extend_from_slice(&self.outsiders);
        holders
    }

    /// 番号 `thread` のスレッド (実行の外のプロセスは、その番号) の nice 値と I/O の優先度。
    pub(super) fn standing<'a>(&'a mut self, task: &'a mut Task<M::Cpu>, thread: u32) -> Option<(&'a mut Niceness, &'a mut IoPriority)> {
        if thread == task.thread {
            return Some((&mut task.own.niceness, &mut task.own.io));
        }
        for outsider in &mut self.outsiders {
            if outsider.process == thread {
                return Some((&mut outsider.niceness, &mut outsider.io));
            }
        }
        self.tasks.standing(thread)
    }

    /// 呼んだプロセスを除く、動けるプロセスの数 (割り込めずに待つものも数える)。
    pub(super) fn active(&self) -> u64 {
        self.tasks.count(|run, halted| matches!(run, Run::Ready | Run::Suspended) && !halted)
    }

    /// `task` の呼んだ sysinfo の様子を `at` に書き、戻す答えを返す。主記憶は一つの対応づけの上限と同じ量で、置いている内容と
    /// 根の木 (tmpfs) の使う量の残りが空いている。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: 起動からの時間・負荷・主記憶・プロセスの数 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task — 前の部分を書いた後で断る
    pub(super) fn system<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, uptime: u64, at: u64) -> Result<u64, End> {
        let usage = self.usage(memories, task, disk)?;
        let system = System {
            uptime: super::told::boot_shift(disk, task.thread).seen(uptime),
            loads: self.load.levels(),
            total: usage.total,
            free: usage.free,
            shared: usage.shared,
            processes: len64(self.tasks.len()).saturating_add(1),
        };
        let words = match M::ABI {
            Abi::I386 => Words::Narrow,
            Abi::Arm64 | Abi::X64 => Words::Long,
        };
        let bytes = system.record(words);
        let mut memory = memories.of(task.placed.process)?;
        Ok(if M::ABI.reaches(at, len64(bytes.len())) && memory.copy_out(at, &bytes)? == bytes.len() { 0 } else { failure(Errno::BadAddress) })
    }

    /// 主記憶の使い方。主記憶は一つの対応づけの上限と同じ量で、置いている内容と根の木 (tmpfs) の使う量の残りが空いている。
    pub(super) fn usage<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>) -> Result<Usage, End> {
        let root = disk.files.volume(sake_files::Path::here(b"/")).map_err(broken)?;
        let files = root.blocks.saturating_sub(root.free).saturating_mul(PAGE_BYTES);
        // (写したプロセスと分け合う所は番号ごとに、vfork で借りたメモリは空間ごとに、一度数える)
        let mut mappings = BTreeMap::new();
        let (mut counted, mut committed, mut locked) = (Vec::new(), 0_u64, 0_u64);
        let mut placed = self.tasks.placed();
        placed.push(task.placed.process);
        for space in placed {
            if counted.contains(&space) {
                continue;
            }
            counted.push(space);
            let memory = memories.of(space)?;
            committed = committed.saturating_add(memory.committed());
            locked = locked.saturating_add(memory.locked_bytes());
            for (number, size, bytes) in memory.shared_resident()? {
                let held = mappings.entry(number).or_insert((0_u64, 0_u64));
                *held = (held.0.max(size), held.1.max(bytes));
            }
        }
        let (mut size, mut mapped) = (0_u64, 0_u64);
        for (each, bytes) in mappings.values() {
            size = size.saturating_add(*each);
            mapped = mapped.saturating_add(*bytes);
        }
        // (System V の共有メモリは、置いた量と約束した量を組の側で数える)
        mapped = mapped.saturating_add(memories.spaces.sparse_total());
        size = size.saturating_add(self.ipc.reserved());
        let held = memories.spaces.held_bytes();
        Ok(Usage {
            total: MACHINE_MEMORY,
            free: MACHINE_MEMORY.saturating_sub(held).saturating_sub(files),
            shared: files.saturating_add(mapped),
            private: held.saturating_sub(mapped),
            mapped,
            committed: committed.saturating_add(size),
            locked,
        })
    }

    /// グループの判断に要る、全てのプロセス。`task` は表から外れている呼んだプロセス。
    pub(super) fn members(&self, task: &Task<M::Cpu>) -> Vec<Member> {
        let mut members = Vec::new();
        self.tasks.all_members(&mut members);
        members.extend([task.process.member(), self.outer]);
        members
    }

    /// プロセスグループとセッションの呼び出しを処理し、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 番号 1 のプロセスを指す呼び出しは扱わない使い方
    /// - 後: [`groups`] の判断の通り @test(groups_behave_like_linux)
    pub(super) fn jobs<S: Store>(&mut self, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, wanted: JobCall) -> Result<u64, Case> {
        let members = self.members(task);
        let caller = task.process.number();
        let found = |process: u32| {
            if process == 1 {
                return Err(Case::OtherProcess);
            }
            let process = if process == 0 { caller } else { process };
            Ok(members.iter().find(|member| member.process == process))
        };
        let absent = failure(Errno::NoProcess);
        let seen = |global: u32| u64::from(self.pids.view(task.thread).shown(global).number());
        Ok(match wanted {
            JobCall::Owner { fd, owner, by } => {
                let known = match owner {
                    sake_files::Aim::Group(group) => group == 0 || members.iter().any(|member| member.group == group),
                    sake_files::Aim::Process(_) | sake_files::Aim::Thread(_) => owner.number() <= 1 || [caller, task.thread].contains(&owner.number()) || self.tasks.process_of(owner.number()).is_some(),
                };
                if !known {
                    return Ok(absent);
                }
                disk.files.set_owner_of_signals(fd, owner, by).map_err(|_| Case::OtherProcess)?;
                0
            }
            JobCall::Group(process) => found(process)?.map(|member| seen(member.group)).absent(Absent::NotFound, absent),
            JobCall::Session(process) => found(process)?.map(|member| seen(member.session)).absent(Absent::NotFound, absent),
            JobCall::Join { process, group } => {
                found(process)?;
                match groups::join(&members, groups::Joining { caller, process, group }) {
                    Ok((moved, group)) => {
                        if moved == caller {
                            task.process.join(group);
                        } else {
                            let Some(moving) = self.tasks.get_mut(moved).and_then(Slot::state_mut) else { return Ok(absent) };
                            moving.join(group);
                        }
                        0
                    }
                    Err(errno) => failure(errno),
                }
            }
            JobCall::Lead => match groups::lead(&members, caller) {
                Ok(session) => {
                    task.process.lead(session);
                    let shown = seen(session);
                    disk.files.leave_terminal();
                    shown
                }
                Err(errno) => failure(errno),
            },
            JobCall::Foreground { number, group } => {
                let session = task.process.member().session;
                match members.iter().find(|member| member.group == group) {
                    None => failure(Errno::NoProcess),
                    Some(member) if member.session != session => failure(Errno::NotPermitted),
                    Some(_) => {
                        disk.files.set_foreground(sake_files::Handover { number, group });
                        0
                    }
                }
            }
        })
    }

    /// `task` の頼んだシグナルを送り、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 実行の外のプロセス (番号 1 と始めの親) を指すもの、止める既定の動作、子を待って止まっている親を終わらせるシグナルは扱わない使い方
    /// - 後: 相手が居なければ ESRCH、次に知らないシグナルは EINVAL。終わって受け取られていないプロセスへは何もせずに 0。スレッドを指す実時間シグナルが一杯なら EAGAIN。他は相手に残して 0。グループへは中の全員へ (実行の外のプロセスには届かない) @test(signals::signals_are_sent_like_linux) @test(groups_behave_like_linux)
    pub(super) fn send(&mut self, task: &mut Task<M::Cpu>, sending: Sending) -> Result<u64, Case> {
        let sender = task.process.identity(&task.own);
        let Sending { to, group, signal, directed } = sending;
        let recipients = match to {
            Recipient::Process(number) => {
                // (番号 1 は root のものなので、他の利用者は、番号を確かめた後で断られる)
                if number == 1 && sender.user.number() != 0 {
                    // (番号 1 のプロセスのスレッドは、番号 1 の一つだけ)
                    if group.is_some_and(|group| group != number) {
                        return Ok(failure(Errno::NoProcess));
                    }
                    let known = signal == 0 || Signal::numbered(signal).is_some();
                    return Ok(failure(if known { Errno::NotPermitted } else { Errno::Invalid }));
                }
                if number == 1 || number == self.outer.process {
                    return Err(Case::OtherProcess);
                }
                // (スレッドの番号は、そのプロセスを指す)
                match self.owner(task, number) {
                    Some(process) => vec![process],
                    None => Vec::new(),
                }
            }
            Recipient::OwnGroup | Recipient::Group(_) => groups::recipients(&self.members(task), sender.process, to),
            // (名前空間の中の -1 は、見えるもののうち、そこの番号 1 を除く)
            Recipient::Everyone => {
                let mut all = groups::recipients(&self.members(task), sender.process, to);
                let view = self.pids.view(task.thread);
                all.retain(|&process| view.sees(process) && view.shown(process).number() != 1);
                all
            }
        };
        if recipients.is_empty() || group.is_some_and(|group| recipients.first() != Some(&group)) {
            return Ok(failure(Errno::NoProcess));
        }
        if signal == 0 {
            return Ok(0);
        }
        let Some(signal) = Signal::numbered(signal) else { return Ok(failure(Errno::Invalid)) };
        let queue = if directed { Queue::Thread } else { Queue::Process };
        let mut answer = 0;
        let mut continued = Vec::new();
        let mut signalled = Vec::new();
        for recipient in recipients {
            let own = recipient == sender.process;
            let thread = if let (true, Recipient::Process(named)) = (directed, to) {
                named
            } else if own {
                task.thread
            } else {
                // (終わって受け取られていないプロセスには、何も残さない)
                let Some(leader) = self.tasks.leader(recipient) else { continue };
                leader
            };
            // (送り手の番号は、受ける側の名前空間のもの)
            let from = self.pids.view(thread).shown(sender.process);
            let cause = if directed { Cause::Directed { process: from, user: sender.user } } else { Cause::Sent { process: from, user: sender.user } };
            if thread == task.thread {
                answer = schedule::post(&mut task.process.handlers, &mut task.signals, false, signal, cause, queue).map_err(unsendable)?;
                if signal == Signal::CONTINUE {
                    signalled.push(recipient);
                }
                continue;
            }
            // (先に終わった長のスレッドにも、何も残さない)
            let found = if own {
                self.tasks.sibling_mut(recipient, thread).map(|entry| (&mut task.process, entry))
            } else {
                self.tasks.thread_mut(thread).map(|table::Held { state, entry }| (state, entry))
            };
            let Some((held, entry)) = found else { continue };
            let suspended = entry.run == Run::Suspended;
            answer = schedule::post(&mut held.handlers, &mut entry.strand.signals, suspended, signal, cause, queue).map_err(unsendable)?;
            // (続けるシグナルと SIGKILL は、止めていても無視していても、止まったプロセスを進める)
            if signal == Signal::CONTINUE {
                signalled.push(recipient);
            }
            if signal == Signal::CONTINUE || signal == Signal::KILL {
                let resumed = held.job.resume();
                if resumed && signal == Signal::CONTINUE {
                    continued.push(recipient);
                }
            }
        }
        for process in signalled {
            self.trap_continued(process, Some(task));
        }
        for process in continued {
            self.tell_parent(Some(task), process, jobcontrol::Change::Continued);
        }
        Ok(answer)
    }
}
