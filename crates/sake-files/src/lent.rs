//! 開いたものを、別のプロセスの記述子の表に置く (seccomp の `SECCOMP_IOCTL_NOTIF_ADDFD`)。

use crate::store::Store;
use crate::{Answer, Failure, Files, Refusal};

/// 置くまで持つものに数えている開いたもの。[`Files::place`] か [`Files::give_back`] で手放す。
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Lent(u64);

impl<S: Store> Files<S> {
    /// 記述子の開いたものを、置くまで持つ。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 元の記述子を閉じても、開いたものは残る @test(a_lent_description_is_placed_in_another_table)
    pub fn borrow_out(&mut self, fd: i32) -> Answer<Lent> {
        let id = self.table.description_id(fd)?;
        self.table.add_holder(id)?;
        Ok(Lent(id))
    }

    /// 持っている開いたものを、今の表の記述子に置いて番号を返す。`at` が無ければ空いている最も小さい番号、あればその番号を閉じてから置く。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ `Refusal::TooManyOpen`、`at` が記述子の番号でなければ `Refusal::BadDescriptor`。拒んでも持ったものは手放す
    /// - 後: 置いた記述子 @test(a_lent_description_is_placed_in_another_table)
    pub fn place(&mut self, lent: Lent, at: Option<i32>, close_on_exec: bool) -> Answer<i32> {
        let fd = match at {
            Some(fd) if self.table.is_number(fd) => Ok(fd),
            Some(_) => Err(Failure::Refused(Refusal::BadDescriptor)),
            None => self.table.lowest(0),
        };
        let fd = match fd {
            Ok(fd) => fd,
            Err(refused) => {
                self.give_back(lent)?;
                return Err(refused.into());
            }
        };
        if self.table.is_open(fd) {
            self.close(fd)?;
        }
        self.table.insert(fd, lent.0, close_on_exec);
        Ok(fd)
    }

    /// 置かずに手放す。
    ///
    /// # 契約
    /// - 後: 他に持つものが無ければ、開いたものを片付ける @test(a_lent_description_is_placed_in_another_table)
    pub fn give_back(&mut self, Lent(id): Lent) -> Answer<()> {
        self.table.orphan([id]);
        self.discard_orphaned()
    }
}

#[cfg(test)]
mod tests;
