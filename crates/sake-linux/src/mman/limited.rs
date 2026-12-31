//! プロセスの資源の上限に収まるかの確かめ。

use core::ops::Range;

use kome::Access;
use sake_guestmem::region::Region;
use sake_linux_core::limits::Limits;
use sake_process::areas::{Area, Areas, Kind};

use super::ProcessMemory;

/// データとして数える所 (書ける自分だけの所で、スタックでないもの)。
pub(super) const fn is_data(area: &Area) -> bool {
    !matches!(area.kind, Kind::Stack | Kind::Shared(_) | Kind::Shown(_)) && area.prot.allows(Access::Write)
}

/// `range` の中で、`counted` が認める所のバイト数。
pub(super) fn held(areas: &Areas, range: &Range<u64>, counted: fn(&Area) -> bool) -> u64 {
    let mut total = 0_u64;
    for area in areas.as_slice().iter().filter(|area| counted(area)) {
        total = total.saturating_add(area.end.min(range.end).saturating_sub(area.start.max(range.start)));
    }
    total
}

/// 全ての番地。
pub(super) const EVERYWHERE: Range<u64> = 0..u64::MAX;

impl<R: Region> ProcessMemory<'_, R> {
    /// このメモリを使うプロセスの上限を `limits` にする。
    pub(crate) const fn obey(&mut self, limits: &Limits) {
        self.layout.stack_limit = limits.stack();
        self.layout.memory_limit = limits.memory();
    }

    /// `replaced` にあるものを除いて `added` バイトを置いても、上限に収まるか。`data` は、置くものがデータか。
    ///
    /// # 契約
    /// - 後: 番地の範囲の上限と、データならその上限に収まれば真 @test(sake-linux::native processes_behave_like_linux)
    pub(super) fn admits(&self, replaced: &Range<u64>, added: u64, data: bool) -> bool {
        let after = |counted: fn(&Area) -> bool| held(&self.layout.areas, &EVERYWHERE, counted).saturating_sub(held(&self.layout.areas, replaced, counted)).saturating_add(added);
        self.layout.memory_limit.holds(after(|_| true)) && (!data || self.layout.memory_limit.holds_data(after(is_data)))
    }

    /// 今の対応づけが、上限に収まっているか。実行を始めたプログラムは、収まらなければ始まらない。
    pub(crate) fn within_limits(&self) -> bool {
        self.admits(&(0..0), 0, true)
    }
}
