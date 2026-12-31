//! 名前空間の記述子への呼び出し。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Namespace, Space};
use sake_guestmem::region::Region;
use sake_linux_core::namespace::{self, Kind, Reply};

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
        Ok(match namespace::answer(asked, kind(of.space))? {
            Reply::Value(value) => value.into(),
            Reply::OpenOwner => shown(self.disk.files.open_namespace(Namespace::initial(Space::User), true).map_err(failure)?),
            Reply::WriteUser(user) => {
                if self.memory.copy_out(at, &user.to_le_bytes())? < 4 {
                    return Err(Errno::BadAddress.into());
                }
                0
            }
        })
    }
}
