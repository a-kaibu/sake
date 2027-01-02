//! プロセスの増減と名前空間の表を、ファイルの側へ合わせる。

use sake_files::store::Store;
use sake_files::{Answer, Locking, Namespace, Process, Space};
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::clone::{Entering, Sharing};
use sake_linux_core::ipc::spaces::Spaces;
use sake_linux_core::pidns;
use sake_linux_core::userns::places::Place;
use sake_linux_core::userns::table::{Credentials, Fork};
use sake_linux_core::uts::Names;

use super::{Disk, SYSTEM};
use crate::calls::{DOMAIN_NAME, NODE_NAME};
use crate::errno::Errno;

impl<S: Store> Disk<S> {
    /// 今のプロセスを写した、番号 `child` のプロセスのファイルを作り、`/proc` に見せる。
    ///
    /// # 契約
    /// - 拒む: もう居る番号なら内部の食い違い
    /// - 後: 子は親と同じ開いたものを分け合い、`/proc/<番号>` がある @test(processes_behave_like_linux)
    pub(crate) fn fork(&mut self, Who { process: parent, thread }: Who, child: u32, sharing: Sharing) -> Answer<()> {
        self.files.fork(Process(child))?;
        self.files.reveal(Process(child), SYSTEM)?;
        self.users.fork(Fork { parent, child });
        self.cores.fork(Fork { parent, child });
        self.hosts.fork(Fork { parent: thread, child });
        match sharing {
            Sharing::Copy | Sharing::CopyAndWait => self.times.fork(Fork { parent: thread, child }),
            Sharing::Borrow => self.times.share(Fork { parent: thread, child }),
        }
        self.cgroups.fork(Fork { parent: thread, child });
        self.mounts.fork(Fork { parent, child });
        self.settle_mounts_link(child)?;
        self.settle_user(child)?;
        self.settle_host(child)?;
        self.settle_time(child)?;
        self.settle_cgroup(child)
    }

    /// 今のプロセス `process` の新しいスレッド `thread` を `/proc` に見せる。
    ///
    /// # 契約
    /// - 後: `/proc/<番号>/task/<スレッド>` がある @test(thread_directories_match_linux)
    pub(crate) fn add_thread(&mut self, process: u32, thread: u32) -> Answer<()> {
        self.files.add_thread(Process(process), thread, SYSTEM)
    }

    /// `execve` したプロセス `process` の前の空間を、開いていた `/proc/<番号>/mem` から外す。
    ///
    /// # 契約
    /// - 後: 前の記述子からは何も読めない @test(proc_memory_behaves_like_linux)
    pub(crate) fn renew_address_space(&mut self, process: u32) -> Answer<()> {
        self.files.renew_address_space(Process(process), SYSTEM)
    }

    /// 終わったプロセス `process` を `/proc` と名前空間の表から除く。
    ///
    /// # 契約
    /// - 拒む: [`Files::forget`] と同じ
    /// - 後: `/proc/<番号>` は無い @test(processes_behave_like_linux)
    pub(crate) fn forget(&mut self, process: u32) -> Answer<()> {
        self.users.forget(process);
        self.hosts.forget(process);
        self.times.forget(process);
        self.cgroups.forget(process);
        self.mounts.forget(process);
        self.files.forget(Process(process))
    }

    /// 名前空間の表の通りに、プロセス `process` の許しの判断と `/proc/<番号>/ns/user` を合わせる。
    ///
    /// # 契約
    /// - 後: 始めの名前空間のプロセスは何もしない @test(processes_behave_like_linux)
    pub(crate) fn settle_user(&mut self, process: u32) -> Answer<()> {
        let Some(number) = self.users.number(process) else { return Ok(()) };
        let overridden = self.users.overridden(process).map(|held| sake_files::Identity { user: held.user.number(), group: held.group.number() });
        self.files.join_user_namespace(Process(process), number, overridden, SYSTEM)
    }

    /// 全てのプロセスを、名前空間の表の通りに合わせる (対応を書くと、同じ名前空間のプロセスの許しが変わる)。
    ///
    /// # 契約
    /// - 後: 終わったプロセスは飛ばす @test(processes_behave_like_linux)
    pub(crate) fn settle_users(&mut self) -> Answer<()> {
        let members: Vec<u32> = self.users.members().collect();
        for process in members {
            if self.files.holdings(Process(process)).is_some() {
                self.settle_user(process)?;
            }
        }
        Ok(())
    }

    /// スレッドを新しい名前空間に入れる。利用者の名前空間が先で、他の名前空間の持ち主はそれになる。
    ///
    /// # 契約
    /// - 拒む: [`Users::create`] の通り
    /// - 後: 新しい名前空間に居て、`/proc/<番号>/ns` がそれを指す @test(namespaces_look_like_linux)
    pub(crate) fn enter(&mut self, Who { process, thread }: Who, own: Credentials, entering: Entering, ipc: &mut Spaces) -> Result<(), Entry> {
        if entering.user {
            self.users.create(process, own).map_err(Entry::Refused)?;
            self.settle_user(process).map_err(Entry::Files)?;
        }
        if entering.mount {
            self.enter_mounts(process).map_err(Entry::Files)?;
        }
        if entering.uts {
            let names = self.host_names(thread);
            self.hosts.create(thread, self.users.place(process), names);
            if thread == process {
                self.settle_host(process).map_err(Entry::Files)?;
            }
        }
        if entering.time {
            self.times.create(thread, self.users.place(process));
            if thread == process {
                self.settle_time(process).map_err(Entry::Files)?;
            }
        }
        if entering.cgroup {
            self.cgroups.create(thread, self.users.place(process));
            if thread == process {
                self.settle_cgroup(process).map_err(Entry::Files)?;
            }
        }
        if !entering.ipc {
            return Ok(());
        }
        ipc.create(thread, self.users.place(process));
        if thread == process {
            self.settle_ipc(process, ipc).map_err(Entry::Files)?;
        }
        Ok(())
    }

    /// プロセスを、今の繋ぎの写しの新しい名前空間に入れる。弱い利用者の名前空間への写しは外せない。
    fn enter_mounts(&mut self, process: u32) -> Answer<()> {
        let before = match self.mounts.number(process) {
            Some(number) => self.mounts.owner_numbered(number),
            None => None,
        };
        let owner = self.users.place(process);
        let locking = if before.absent(Absent::NotFound, Place::INITIAL) == owner { Locking::Kept } else { Locking::Locked };
        self.mounts.create(process, owner);
        let Some(number) = self.mounts.number(process) else { return Err(sake_files::Failure::Broken("作った名前空間の番号が無い")) };
        self.files.unshare_mounts(Process(process), number, locking)?;
        self.settle_mounts_link(process)
    }

    /// 繋いだ所の名前空間の表の通りに、`/proc/<番号>/ns/mnt` を合わせる。
    pub(crate) fn settle_mounts_link(&mut self, process: u32) -> Answer<()> {
        let space = match self.mounts.number(process) {
            Some(number) => Namespace { space: Space::Mount, number },
            None => Namespace::initial(Space::Mount),
        };
        self.files.join_namespace(Process(process), space, SYSTEM)
    }

    /// 時刻の名前空間の表の通りに、`/proc/<番号>/ns` の `time` と `time_for_children` を合わせる。長のスレッドのものを指す。
    pub(crate) fn settle_time(&mut self, process: u32) -> Answer<()> {
        let space = match self.times.number(process) {
            Some(number) => Namespace { space: Space::Time, number },
            None => Namespace::initial(Space::Time),
        };
        self.files.join_namespace(Process(process), space, SYSTEM)?;
        self.files.join_time_for_children(Process(process), self.times.number_for_children(process), SYSTEM)
    }

    /// cgroup の名前空間の表の通りに、`/proc/<番号>/ns/cgroup` を合わせる。
    pub(crate) fn settle_cgroup(&mut self, process: u32) -> Answer<()> {
        let space = match self.cgroups.number(process) {
            Some(number) => Namespace { space: Space::Cgroup, number },
            None => Namespace::initial(Space::Cgroup),
        };
        self.files.join_namespace(Process(process), space, SYSTEM)
    }

    /// PID の名前空間の表の通りに、`/proc/<番号>/ns` の `pid` と `pid_for_children` を合わせる。長のスレッドのものを指す。
    pub(crate) fn settle_pid(&mut self, process: u32, pids: &pidns::Spaces) -> Answer<()> {
        let named = |number: Option<u32>| match number {
            Some(number) => Namespace { space: Space::Pid, number },
            None => Namespace::initial(Space::Pid),
        };
        self.files.join_namespace(Process(process), named(pids.number(process)), SYSTEM)?;
        // (番号 1 の生まれていない名前空間は、指すものが無い)
        let born = match pids.number_for_children(process) {
            Ok(number) => Some(named(number)),
            Err(_) => None,
        };
        self.files.join_pid_for_children(Process(process), born, SYSTEM)
    }

    /// IPC の名前空間の表の通りに、`/proc/<番号>/ns/ipc` を合わせる。長のスレッドの名前空間を指す。
    pub(crate) fn settle_ipc(&mut self, process: u32, ipc: &Spaces) -> Answer<()> {
        let space = match ipc.number(process) {
            Some(number) => Namespace { space: Space::Ipc, number },
            None => Namespace::initial(Space::Ipc),
        };
        self.files.join_namespace(Process(process), space, SYSTEM)
    }

    /// スレッド `thread` の見る機械と領域の名前。
    pub(crate) fn host_names(&self, thread: u32) -> Names {
        match self.hosts.names(thread) {
            Some(names) => names.clone(),
            None => Names { node: NODE_NAME.to_bytes().to_vec(), domain: DOMAIN_NAME.to_bytes().to_vec() },
        }
    }

    /// 名前の名前空間の表の通りに、`/proc/<番号>/ns/uts` を合わせる。
    pub(crate) fn settle_host(&mut self, process: u32) -> Answer<()> {
        let space = match self.hosts.number(process) {
            Some(number) => Namespace { space: Space::Uts, number },
            None => Namespace::initial(Space::Uts),
        };
        self.files.join_namespace(Process(process), space, SYSTEM)
    }
}

/// 名前空間を移るスレッドと、そのプロセス。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Who {
    pub(crate) process: u32,
    pub(crate) thread: u32,
}

/// 名前空間に入れない理由。
#[derive(Debug)]
pub(crate) enum Entry {
    /// Linux も断る。
    Refused(Errno),
    /// ファイルの層の失敗。
    Files(sake_files::Failure),
}
