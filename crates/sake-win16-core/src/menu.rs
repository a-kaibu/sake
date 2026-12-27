//! ChangeMenu の操作。

/// 項目を変える (MF_CHANGE)。
const CHANGE: u32 = 0x80;
/// 末尾へ足す (MF_APPEND)。
const APPEND: u32 = 0x100;
/// 項目を捨てる (MF_DELETE)。
const DELETE: u32 = 0x200;
/// 項目を外す (MF_REMOVE)。
const REMOVE: u32 = 0x1000;

/// ChangeMenu の操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 捨てる (DeleteMenu)。
    Delete,
    /// 外す (RemoveMenu)。
    Remove,
    /// 末尾へ足す (AppendMenu)。
    Append,
    /// 変える (ModifyMenu)。
    Modify,
    /// 前に入れる (InsertMenu)。
    Insert,
}

impl Change {
    /// ChangeMenu の旗 `flags` の操作と、操作のビットを除いた旗。
    ///
    /// # 契約
    /// - 後: 捨てる、外す、足す、変えるの順に見て、どれも無ければ前に入れる。操作のビットは残らない @test(one_operation_comes_out_of_the_flags)
    #[must_use]
    pub const fn of(flags: u32) -> (Change, u32) {
        let change = if flags & DELETE != 0 {
            Change::Delete
        } else if flags & REMOVE != 0 {
            Change::Remove
        } else if flags & APPEND != 0 {
            Change::Append
        } else if flags & CHANGE != 0 {
            Change::Modify
        } else {
            Change::Insert
        };
        (change, flags & !(CHANGE | APPEND | DELETE | REMOVE))
    }
}

#[cfg(test)]
mod tests;
