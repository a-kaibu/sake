//! `setns`。名前空間の記述子か pidfd から、呼んだスレッドを名前空間に入れる。確かめを全て済ませてから移る。

use sake_files::store::Store;
use sake_files::{Failure, Namespace, Refusal, Space};
use sake_linux_core::namespace::Kind;
use sake_linux_core::setns::{self, Entry, Rejoining};
use sake_linux_core::userns::places::{Asker, Place};
use sake_linux_core::userns::table::Users;
use sake_num::{Absent, OrAbsent as _};

use super::{Memories, Processes, failure};
use crate::disk::Disk;
use crate::end::{End, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::run::table::{Slot, Task};

/// pidfd から入る種類を、入る順に並べたもの。
const ORDER: [(Kind, Space); 8] = [
    (Kind::User, Space::User),
    (Kind::Mount, Space::Mount),
    (Kind::Uts, Space::Uts),
    (Kind::Ipc, Space::Ipc),
    (Kind::Pid, Space::Pid),
    (Kind::Cgroup, Space::Cgroup),
    (Kind::Network, Space::Network),
    (Kind::Time, Space::Time),
];

/// 呼んだ側の渡した `setns` の引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Joining {
    pub(super) fd: i32,
    pub(super) flags: u32,
    /// プロセスにスレッドが他に無い。
    pub(super) alone: bool,
}

/// 作った名前空間の番号。始めのものは `None`。
fn made(namespace: Namespace) -> Option<u32> {
    (namespace != Namespace::initial(namespace.space)).then_some(namespace.number)
}

impl<M: Machine> Processes<M> {
    /// `setns` を行い、戻す答えを返す。`now` は今の時刻の秒。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、名前空間でも pidfd でもないか旗が合わなければ EINVAL、相手が居なければ ESRCH、
    ///   資格の届かない相手か権限の足りない名前空間なら EPERM
    /// - 後: 全て入れるときだけ、呼んだスレッドが入る @test(namespaces_look_like_linux)
    pub(super) fn join_namespaces<S: Store>(&mut self, task: &Task<M::Cpu>, disk: &mut Disk<S>, asked: Joining, now: u64) -> Result<u64, End> {
        Ok(match self.joined(task, disk, asked)? {
            Ok(entered) => {
                self.enter_joined(task, disk, &entered, (asked.alone, now))?;
                0
            }
            Err(errno) => failure(errno),
        })
    }

    /// 入る名前空間を全て確かめて、移った後の利用者の表と、入る名前空間を返す。
    fn joined<S: Store>(&self, task: &Task<M::Cpu>, disk: &Disk<S>, Joining { fd, flags, alone }: Joining) -> Result<Result<(Users, Vec<(Kind, Namespace)>), Errno>, End> {
        let pid = task.process.number();
        let asker = Asker { process: pid, user: task.own.credentials().user };
        let named = match disk.files.namespace_of(fd) {
            Ok(named) => named,
            Err(Failure::Refused(Refusal::BadDescriptor)) => return Ok(Err(Errno::BadDescriptor)),
            Err(_) => return Err(state("名前空間の記述子を読めない")),
        };
        let wanted = if let Some(namespace) = named {
            let Some(&(kind, _)) = ORDER.iter().find(|(_, space)| *space == namespace.space) else { return Err(state("名前空間の種類が無い")) };
            match setns::named(flags, kind) {
                Ok(_) => vec![(kind, namespace)],
                Err(errno) => return Ok(Err(errno)),
            }
        } else {
            let Ok(target) = disk.files.process_of(fd) else { return Ok(Err(Errno::Invalid)) };
            let flags = match setns::chosen(flags) {
                Ok(flags) => flags,
                Err(errno) => return Ok(Err(errno)),
            };
            if let Err(errno) = self.readable(task, &disk.users, target) {
                return Ok(Err(errno));
            }
            let mut chosen = Vec::new();
            for (kind, space) in ORDER {
                if flags & kind.flag() != 0 {
                    chosen.push((kind, self.held_by(disk, target, space)));
                }
            }
            chosen
        };
        let mut users = disk.users.clone();
        for &(kind, namespace) in &wanted {
            let checked = match kind {
                Kind::User => {
                    let place = match made(namespace) {
                        Some(number) => users.numbered(number).ok_or_else(|| state("利用者の名前空間が無い"))?,
                        None => Place::INITIAL,
                    };
                    let checked = setns::user(Rejoining { there: users.place(pid) == place, alone, capable: users.capable_in(asker, place) });
                    if checked.is_ok() {
                        users.join(pid, place);
                    }
                    checked
                }
                Kind::Uts | Kind::Ipc | Kind::Mount | Kind::Network | Kind::Pid | Kind::Time | Kind::Cgroup => {
                    let held = match kind {
                        Kind::Uts => made(namespace).and_then(|number| disk.hosts.owner_numbered(number)),
                        Kind::Ipc => made(namespace).and_then(|number| self.ipc.owner_numbered(number)),
                        Kind::Time => made(namespace).and_then(|number| disk.times.owner_numbered(number)),
                        Kind::Cgroup => made(namespace).and_then(|number| disk.cgroups.owner_numbered(number)),
                        Kind::Pid => made(namespace).and_then(|number| self.pids.owner_numbered(number)),
                        Kind::Mount => made(namespace).and_then(|number| disk.mounts.owner_numbered(number)),
                        Kind::User | Kind::Network => None,
                    };
                    // (作っていない名前空間は、始めの利用者の名前空間のもの)
                    let owner = held.absent(Absent::NotFound, Place::INITIAL);
                    let entry = Entry { over_target: users.capable_in(asker, owner), over_own: users.capable_in(asker, users.place(pid)) };
                    // (PID の名前空間は、居る名前空間かその子孫にだけ入れる)
                    setns::owned(kind, alone, entry).and_then(|()| if kind == Kind::Pid { self.pids.may_join(task.thread, made(namespace)) } else { Ok(()) })
                }
            };
            if let Err(errno) = checked {
                return Ok(Err(errno));
            }
        }
        Ok(Ok((users, wanted)))
    }

    /// pidfd の指すプロセス `target` の名前空間を、呼んだプロセスが読んでよいか (Linux の `PTRACE_MODE_READ`)。
    fn readable(&self, task: &Task<M::Cpu>, users: &Users, target: u32) -> Result<(), Errno> {
        let pid = task.process.number();
        if target == pid {
            return Ok(());
        }
        let mine = task.own.credentials();
        // (実行の外のプロセスは、始めの利用者だけが読める)
        if target == self.outer.process || self.outsiders.iter().any(|holder| holder.process == target) {
            return if mine.user.number() == 0 { Ok(()) } else { Err(Errno::NotPermitted) };
        }
        if matches!(self.tasks.get(target), Some(Slot::Zombie(_))) {
            return Err(Errno::NoProcess);
        }
        let Some((held, entry)) = self.tasks.thread(target) else { return Err(Errno::NoProcess) };
        let reach = users.reach(Asker { process: pid, user: mine.user }, held.number());
        if mine.may_attach(entry.strand.own.credentials(), reach) { Ok(()) } else { Err(Errno::NotPermitted) }
    }

    /// プロセス `process` の居る `space` の名前空間。
    fn held_by<S: Store>(&self, disk: &Disk<S>, process: u32, space: Space) -> Namespace {
        let number = match space {
            Space::User => disk.users.number(process),
            Space::Uts => disk.hosts.number(process),
            Space::Ipc => self.ipc.number(process),
            Space::Time => disk.times.number(process),
            Space::Cgroup => disk.cgroups.number(process),
            Space::Pid => self.pids.number(process),
            Space::Mount => disk.mounts.number(process),
            Space::Network => None,
        };
        match number {
            Some(number) => Namespace { space, number },
            None => Namespace::initial(space),
        }
    }

    /// 確かめた名前空間に入り、`/proc/<番号>/ns` を合わせる。
    fn enter_joined<S: Store>(&mut self, task: &Task<M::Cpu>, disk: &mut Disk<S>, (users, wanted): &(Users, Vec<(Kind, Namespace)>), (alone, now): (bool, u64)) -> Result<(), End> {
        let (pid, thread) = (task.process.number(), task.thread);
        let broken = |_| state("名前空間のリンクを合わせられない");
        disk.users = users.clone();
        for &(kind, namespace) in wanted {
            match kind {
                Kind::User => disk.settle_user(pid).map_err(broken)?,
                Kind::Uts => {
                    disk.hosts.join(thread, made(namespace));
                    if thread == pid {
                        disk.settle_host(pid).map_err(broken)?;
                    }
                }
                Kind::Ipc => {
                    self.ipc.join(thread, made(namespace));
                    if thread == pid {
                        disk.settle_ipc(pid, &self.ipc).map_err(broken)?;
                    }
                    // (他のスレッドがあれば、取り消しの並びはそのスレッドに残る)
                    if alone {
                        self.ipc.exit_semaphores(pid, now);
                    }
                }
                Kind::Time => {
                    disk.times.join(thread, made(namespace));
                    if thread == pid {
                        disk.settle_time(pid).map_err(broken)?;
                    }
                }
                Kind::Cgroup => {
                    disk.cgroups.join(thread, made(namespace));
                    if thread == pid {
                        disk.settle_cgroup(pid).map_err(broken)?;
                    }
                }
                Kind::Pid => {
                    self.pids.join(thread, made(namespace)).map_err(|_| state("PID の名前空間に入れない"))?;
                    if thread == pid {
                        disk.settle_pid(pid, &self.pids).map_err(broken)?;
                    }
                }
                // (繋いだ所の名前空間は、スレッドが他に無いプロセスだけが移れる)
                Kind::Mount => {
                    disk.mounts.join(pid, made(namespace));
                    disk.files.join_mounts(sake_files::Process(pid), made(namespace)).map_err(broken)?;
                    disk.settle_mounts_link(pid).map_err(broken)?;
                }
                // (始めの名前空間だけがあり、入っても何も変わらない)
                Kind::Network => {}
            }
        }
        Ok(())
    }

    /// 居るスレッドも開いた記述子も無くなった名前空間の中のものを消す。
    pub(super) fn reap_namespaces<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, disk: &Disk<S>) -> Result<(), End> {
        if !self.ipc.orphaned() {
            return Ok(());
        }
        for backing in self.ipc.reap(&disk.files.opened_namespaces(Space::Ipc)) {
            memories.spaces.discard_sparse(sake_process::space::Object::Segment(backing.0))?;
        }
        Ok(())
    }
}
