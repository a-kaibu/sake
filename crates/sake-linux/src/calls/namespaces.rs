//! 名前空間の記述子への呼び出し。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Namespace, Space};
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::pidns::ParentAsked;
use sake_linux_core::namespace::{self, Kind, PidSpace, Relation, Reply};
use sake_linux_core::userns::places::Place;

use crate::calls::Service;
use crate::calls::files::{failure, shown};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// ファイルの層の種類を、判断の種類にする。
const fn kind(space: Space) -> Kind {
    match space {
        Space::Cgroup => Kind::Cgroup,
        Space::Ipc => Kind::Ipc,
        Space::Mount => Kind::Mount,
        Space::Network => Kind::Network,
        Space::Pid => Kind::Pid,
        Space::Time => Kind::Time,
        Space::User => Kind::User,
        Space::Uts => Kind::Uts,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 名前空間 `of` を開いた記述子への、記述子の旗と長さの他の `ioctl`。
    ///
    /// # 契約
    /// - 拒む: 名前空間の問いでなければ ENOTTY。問いは [`namespace::answer`] の通りで、書けない番地なら EFAULT
    /// - 後: 種類の旗か、持ち主の名前空間を開いた記述子 (exec で閉じる) を返すか、持ち主の番号を `at` へ書く @test(namespaces_look_like_linux)
    pub(super) fn namespace_control(&mut self, command: u32, of: Namespace, at: u64) -> Result<u64, Failure> {
        let Some(asked) = namespace::query(command) else { return Err(Errno::NotTerminal.into()) };
        let (owner, related) = self.relation(of);
        Ok(match namespace::answer(asked, kind(of.space), related)? {
            Reply::Value(value) => value.into(),
            Reply::OpenOwner => {
                let user = match self.disk.users.number_of(owner) {
                    Some(number) => Namespace { space: Space::User, number },
                    None => Namespace::initial(Space::User),
                };
                shown(self.disk.files.open_namespace(user, true).map_err(failure)?)
            }
            Reply::OpenPids(parent) => {
                let parent = match parent {
                    PidSpace::Made(number) => Namespace { space: Space::Pid, number },
                    PidSpace::Initial => Namespace::initial(Space::Pid),
                };
                shown(self.disk.files.open_namespace(parent, true).map_err(failure)?)
            }
            Reply::WriteUser(user) => {
                if self.memory.copy_out(at, &user.to_le_bytes())? < 4 {
                    return Err(Errno::BadAddress.into());
                }
                0
            }
        })
    }

    /// `of` の持ち主 (利用者の名前空間なら親) の利用者の名前空間と、呼んだプロセスとの関わり。
    fn relation(&self, of: Namespace) -> (Place, Relation) {
        let users = &self.disk.users;
        let held = users.numbered(of.number);
        let owner = match of.space {
            Space::User => held.and_then(|place| users.parent(place)),
            Space::Uts => Some(self.disk.hosts.owner_numbered(of.number).absent(Absent::NotFound, Place::INITIAL)),
            Space::Ipc => Some(self.ipc.owner_numbered(of.number).absent(Absent::NotFound, Place::INITIAL)),
            Space::Pid => Some(self.pids.owner_numbered(of.number).absent(Absent::NotFound, Place::INITIAL)),
            Space::Cgroup | Space::Mount | Space::Network | Space::Time => Some(Place::INITIAL),
        };
        let caller = users.place(self.process.number());
        let visible = owner.is_some_and(|owner| users.within(owner, caller));
        let made_by = users.owner_of(held.absent(Absent::NotFound, Place::INITIAL));
        let parent_pids = if of.space == Space::Pid { self.pids.parent_seen(ParentAsked { reader: self.number, number: of.number }) } else { None };
        let related = Relation { visible, owner_user: self.view().users.seen(made_by), parent_pids };
        (owner.absent(Absent::NotFound, Place::INITIAL), related)
    }
}
