//! ビットマップの据え付けの状態。

use sake_save::Save;

use super::refusal::Refusal;

#[cfg(test)]
mod tests;

/// Lock の旗 (WICBitmapLockFlags)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// WICBitmapLockRead。
    pub read: bool,
    /// WICBitmapLockWrite。
    pub write: bool,
}

impl Access {
    /// 旗の語。
    ///
    /// # 契約
    /// - 拒む: 読みも書きも立っていなければ `InvalidArgument` (他のビットは見ない)
    /// - 後: 読むか書くかの少なくとも一方 @kani(wic_locks_exclude_writers)
    ///
    /// 篩型で絞らない: 語はどの値でも (拒む)
    pub const fn of(flags: u32) -> Result<Access, Refusal> {
        let access = Access { read: flags & 1 != 0, write: flags & 2 != 0 };
        if access.read || access.write { Ok(access) } else { Err(Refusal::InvalidArgument) }
    }
}

/// 一つのビットマップの、今の据え付け。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Locks {
    /// 無い。
    #[default]
    #[save(1)]
    Free,
    /// 読むだけの据え付けの数。
    #[save(2)]
    Shared(#[save(1)] core::num::NonZeroU32),
    /// 書く据え付けが一つ。
    #[save(3)]
    Exclusive,
}

impl Locks {
    /// 据え付けを一つ足す。
    ///
    /// # 契約
    /// - 拒む: 読むだけどうしの他は `AlreadyLocked` @kani(wic_locks_exclude_writers)
    /// - 後: 足した後の据え付け @kani(wic_locks_exclude_writers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    pub const fn locked(self, access: Access) -> Result<Locks, Refusal> {
        match (self, access.write) {
            (Locks::Free, true) => Ok(Locks::Exclusive),
            (Locks::Free, false) => Ok(Locks::Shared(core::num::NonZeroU32::MIN)),
            (Locks::Shared(count), false) => match count.checked_add(1) {
                Some(count) => Ok(Locks::Shared(count)),
                None => Err(Refusal::AlreadyLocked),
            },
            (Locks::Shared(_), true) | (Locks::Exclusive, _) => Err(Refusal::AlreadyLocked),
        }
    }

    /// 据え付けを一つ外す。
    ///
    /// # 契約
    /// - 後: 足す前の据え付け @kani(wic_locks_exclude_writers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn unlocked(self) -> Locks {
        match self {
            Locks::Free | Locks::Exclusive => Locks::Free,
            Locks::Shared(count) => match core::num::NonZeroU32::new(count.get().wrapping_sub(1)) {
                Some(left) => Locks::Shared(left),
                None => Locks::Free,
            },
        }
    }
}
