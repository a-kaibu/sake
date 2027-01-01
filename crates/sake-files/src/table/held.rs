//! 記述子ではないものが持つ、開いたもの。

use crate::{Answer, Failure};

use super::{Description, Table};

impl Table {
    /// 開いたもの `id` を持つものを一つ増やす。
    pub(crate) fn hold(&mut self, id: u64) -> Answer<()> {
        let held = self.descriptions.get_mut(&id).ok_or(Failure::Broken("持つものが無い"))?;
        held.holders = held.holders.checked_add(1).ok_or(Failure::Broken("持つものが多すぎる"))?;
        self.held.push(id);
        Ok(())
    }

    /// [`Table::hold`] した一つを、片付ける待ちに移す。
    pub(crate) fn unhold(&mut self, id: u64) -> Answer<()> {
        let at = self.held.iter().position(|&held| held == id).ok_or(Failure::Broken("持っていないものを放した"))?;
        self.held.swap_remove(at);
        self.orphan([id]);
        Ok(())
    }

    /// 開いたもの `id`。
    pub(crate) fn lent(&self, id: u64) -> Option<Description> {
        self.descriptions.get(&id).copied()
    }
}
