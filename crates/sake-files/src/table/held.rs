//! 記述子ではないものが持つ、開いたもの。

use crate::{Answer, Failure};

use super::{Description, Descriptor, Table};

/// 貸し出した記述子の番号。ゲストの記述子は 0 以上。
const LENT: i32 = i32::MAX;
/// 記述子でなく輪の表に置くために開く間の、ゲストの見えない番号。
pub(super) const DIVERTED: i32 = i32::MAX - 1;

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

    /// 持っている開いたもの `id` を指す記述子を、ゲストの使わない番号に置く。
    pub(crate) fn lend(&mut self, id: u64) -> Answer<i32> {
        let held = self.descriptions.get_mut(&id).ok_or(Failure::Broken("貸すものが無い"))?;
        held.holders = held.holders.checked_add(1).ok_or(Failure::Broken("持つものが多すぎる"))?;
        if self.descriptors.0.insert(LENT, Descriptor { description: id, close_on_exec: true }).is_some() {
            return Err(Failure::Broken("二つ貸し出した"));
        }
        self.changes = self.changes.saturating_add(1);
        Ok(LENT)
    }

    /// [`Table::lend`] した記述子を片付ける (記述子を閉じたときの鍵の解放は起こさない)。
    pub(crate) fn unlend(&mut self) -> Answer<()> {
        let lent = self.descriptors.0.remove(&LENT).ok_or(Failure::Broken("貸していない"))?;
        self.changes = self.changes.saturating_add(1);
        self.orphan([lent.description]);
        Ok(())
    }

    /// 次に開くものは、見えない番号に置く。
    pub(crate) const fn divert(&mut self) {
        self.diverted = true;
    }

    /// [`Table::divert`] を終えて、開いたものがあれば持って返す。
    pub(crate) fn claim(&mut self) -> Answer<Option<u64>> {
        self.diverted = false;
        let Some(opened) = self.descriptors.0.remove(&DIVERTED) else { return Ok(None) };
        self.hold(opened.description)?;
        self.changes = self.changes.saturating_add(1);
        self.orphan([opened.description]);
        Ok(Some(opened.description))
    }

    /// 開いたもの `id`。
    pub(crate) fn lent(&self, id: u64) -> Option<Description> {
        self.descriptions.get(&id).copied()
    }
}
