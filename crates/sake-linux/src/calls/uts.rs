//! 機械の名前の呼び出しと、名前空間を作る `unshare`。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::clone::Entering;
use sake_linux_core::privileged::Unsharing;
use sake_linux_core::userns::places::Asker;
use sake_linux_core::uts::{self, Field};

use super::{Failure, Service};
use crate::calls::files::failure;
use crate::disk::{Entry, Who};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 呼んだプロセスが、機械の名前の名前空間の持ち主の権限を持つか。
    fn owns_names(&self) -> bool {
        let process = self.process.number();
        let asker = Asker { process, user: self.effective().user };
        self.disk.users.capable_in(asker, self.disk.hosts.owner(self.number))
    }

    /// 呼んだプロセスが、今の利用者の名前空間の権限を持つか。
    pub(super) fn owns_current(&self) -> bool {
        let process = self.process.number();
        let asker = Asker { process, user: self.effective().user };
        self.disk.users.capable_in(asker, self.disk.users.place(process))
    }

    /// `clone` が子を `entering` の名前空間に入れてよいか。
    ///
    /// # 契約
    /// - 拒む: 利用者の名前空間は対応の無い利用者なら EPERM、他の名前空間だけなら権限が無ければ EPERM
    /// - 後: 変えない @test(namespaces_look_like_linux)
    pub(super) fn may_enter(&self, entering: Entering) -> Result<(), Failure> {
        // (根を替えたプロセスは、利用者の名前空間を作れない)
        if entering.user && self.disk.files.rooted() {
            return Err(Errno::NotPermitted.into());
        }
        if entering.user {
            self.disk.users.may_create(self.process.number(), self.effective())?;
        } else if (entering.mount || entering.uts || entering.ipc || entering.time || entering.cgroup || entering.pid) && !self.owns_current() {
            return Err(Errno::NotPermitted.into());
        }
        if entering.pid {
            self.pids.may_create(self.number)?;
        }
        Ok(())
    }

    /// 名前空間を作る `unshare`。
    ///
    /// # 契約
    /// - 拒む: 他の種類の名前空間は権限があれば扱わない使い方、無ければ EPERM。利用者の名前空間はスレッドが他にもあれば EINVAL、
    ///   機械の名前と IPC の名前空間だけなら権限が無ければ EPERM
    /// - 後: 新しい名前空間に居る @test(namespaces_look_like_linux)
    pub(super) fn unshare_namespaces(&mut self, wanted: Unsharing) -> Result<u64, Failure> {
        if !wanted.alone {
            return Err(if wanted.user || self.owns_current() { Failure::Unsupported(Case::Administration) } else { Errno::NotPermitted.into() });
        }
        if !self.sole && wanted.user {
            return Err(Errno::Invalid.into());
        }
        // (スレッドごとの居る所を持たないので、一つのスレッドだけを移せない)
        if !self.sole && wanted.mount {
            return Err(Failure::Unsupported(Case::Administration));
        }
        if wanted.user && self.disk.files.rooted() {
            return Err(Errno::NotPermitted.into());
        }
        if !wanted.user && !self.owns_current() {
            return Err(Errno::NotPermitted.into());
        }
        // (他の名前空間を作る前に、PID の名前空間を作れることを確かめる)
        if wanted.pid {
            self.pids.may_create(self.number)?;
        }
        let (process, own) = (self.process.number(), self.effective());
        let who = Who { process, thread: self.number };
        match self.disk.enter(who, own, Entering { user: wanted.user, mount: wanted.mount, uts: wanted.uts, ipc: wanted.ipc, time: wanted.time, cgroup: wanted.cgroup, pid: wanted.pid }, self.ipc) {
            Ok(()) => {}
            Err(Entry::Refused(errno)) => return Err(errno.into()),
            Err(Entry::Files(broken)) => return Err(failure(broken)),
        }
        if wanted.pid {
            self.pids.create(self.number, self.disk.users.place(process))?;
            if self.number == process {
                self.disk.settle_pid(process, self.pids).map_err(failure)?;
            }
        }
        Ok(0)
    }

    /// `sethostname` と `setdomainname`。
    ///
    /// # 契約
    /// - 拒む: 持ち主の権限が無ければ EPERM、長さが負か 64 を超えれば EINVAL、読めなければ EFAULT
    /// - 後: 同じ名前空間のプロセスが新しい名前を見る @test(namespaces_look_like_linux)
    pub(super) fn set_host_name(&mut self, field: Field, at: u64, length: u32) -> Result<u64, Failure> {
        if !self.owns_names() {
            return Err(Errno::NotPermitted.into());
        }
        let mut name = vec![0; uts::length(length)?];
        if self.memory.copy_in(at, &mut name)? < name.len() {
            return Err(Errno::BadAddress.into());
        }
        self.disk.hosts.set(self.number, field, name)?;
        Ok(0)
    }
}
