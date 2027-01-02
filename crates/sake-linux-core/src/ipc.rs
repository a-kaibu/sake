//! System V IPC の共通の判断: 鍵と番号の表、持ち主と権限。

use crate::userns::Global;
use crate::errno::Errno;

pub mod listing;
pub mod msg;
pub mod sem;
pub mod shm;
pub mod spaces;
mod record;
mod table;
#[cfg(test)]
mod tests;

pub use self::record::{Layout, Ownership};
pub use self::table::{Entry, Found, Get, Table};

/// System V IPC の名前の空間。全てのプロセスが分け合う。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Namespace {
    /// 伝文の列。
    pub messages: msg::Queues,
    /// セマフォの組。
    pub semaphores: sem::Queues,
    /// 共有メモリの組。
    pub segments: shm::Segments,
}

impl Namespace {
    /// スレッド `thread` は、もう何も待たない。
    ///
    /// # 契約
    /// - 後: どの待ちの列にも居ない @test(sake-linux-core ipc::tests::a_forgotten_thread_waits_for_nothing)
    pub fn forget(&mut self, thread: u32) {
        self.messages.forget(thread);
        self.semaphores.forget(thread);
    }
}

/// いつも新しく作る鍵 (`IPC_PRIVATE`)。
pub const PRIVATE: u32 = 0;

/// 権限を問う呼び出し元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caller {
    /// 実効の利用者。
    pub user: Global,
    /// 実効のグループ。
    pub group: Global,
    /// この名前空間の持ち主の利用者の名前空間で、権限 (`CAP_IPC_OWNER` と `CAP_SYS_ADMIN`) を持つ。
    pub capable: bool,
}

impl Caller {
    /// 作ったものの持ち主として記す利用者とグループ。
    #[must_use]
    pub const fn ids(self) -> Credentials {
        Credentials { user: self.user, group: self.group }
    }
}

/// 利用者とグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credentials {
    /// 利用者。
    pub user: Global,
    /// グループ。
    pub group: Global,
}

/// `ipc_perm`: 鍵、持ち主、作った者、権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permission {
    /// 鍵。
    pub key: u32,
    /// 持ち主。
    pub owner: Credentials,
    /// 作った者。
    pub creator: Credentials,
    /// 権限の下の 9 ビット。
    pub mode: u16,
}

/// 頼む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// 読む。
    Read,
    /// 書く。
    Write,
}

impl Permission {
    /// `bits` (`rwx` を三組) の頼む権限が、`caller` にあるか (`ipcperms`)。
    ///
    /// # 契約
    /// - 拒む: 持ち主か作った者なら上の組、同じグループなら中の組、他は下の組に足りなければ EACCES。特権があれば通る
    /// - 後: 足りれば `()` @test(sake-linux-core ipc::tests::permission_follows_the_class)
    pub fn allows(&self, caller: Caller, bits: u32) -> Result<(), Errno> {
        let requested = (bits >> 6 | bits >> 3 | bits) & 7;
        let mode = u32::from(self.mode);
        let granted = if caller.user == self.owner.user || caller.user == self.creator.user {
            mode >> 6
        } else if caller.group == self.owner.group || caller.group == self.creator.group {
            mode >> 3
        } else {
            mode
        };
        if requested & !granted != 0 && !caller.capable { Err(Errno::Access) } else { Ok(()) }
    }

    /// `want` の権限があるか。
    ///
    /// # 契約
    /// - 拒む: 無ければ EACCES
    /// - 後: 読みは 0o444、書きは 0o222 を頼むのと同じ @test(sake-linux-core ipc::tests::permission_follows_the_class)
    pub fn check(&self, caller: Caller, want: Want) -> Result<(), Errno> {
        self.allows(caller, match want {
            Want::Read => 0o444,
            Want::Write => 0o222,
        })
    }

    /// 持ち主を変えるか消してよいか。
    ///
    /// # 契約
    /// - 拒む: 持ち主でも作った者でも特権でもなければ EPERM
    /// - 後: よければ `()` @test(sake-linux-core ipc::tests::permission_follows_the_class)
    pub const fn governs(&self, caller: Caller) -> Result<(), Errno> {
        if caller.user.number() == self.owner.user.number() || caller.user.number() == self.creator.user.number() || caller.capable { Ok(()) } else { Err(Errno::NotPermitted) }
    }
}
