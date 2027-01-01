//! 触れた番地までのスタックの伸び。

use sake_guestmem::region::Region;
use sake_linux_core::limits::{MemoryLimit, StackLimit};
use sake_linux_core::memory_lock::Allowance;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind};
use sake_process::demand::Growth;
use sake_process::space::{Space, is_accessible};
use kome::Access;

use super::GUARD_GAP;
use super::limited::{EVERYWHERE, held};

/// スタックの伸び。
pub(super) struct Growing<'a> {
    /// ファイルを映す所の様子。
    pub(super) views: &'a mut super::Views,
    /// 伸びられる最も低い番地。
    pub(super) raised: u64,
    /// スタックの大きさの上限。
    pub(super) limit: StackLimit,
    /// 番地の範囲の上限を持つもの。
    pub(super) memory: MemoryLimit,
    /// 固定してよい量。固定したスタックは、伸びる分もこれに数える。
    pub(super) allowance: Allowance,
}

impl Growth for Growing<'_> {
    /// スタック `area` を、すぐ下の空きの `to` まで伸ばす。伸ばせたかを返す。
    ///
    /// # 契約
    /// - 後: 下へ伸びる範囲で、大きさの上限と下の隙間を守れるなら、`to` まで伸ばして真 @test(faults_end_with_the_same_signal_as_linux)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, areas: &mut Areas, area: Area, to: u64) -> bool {
        let crowded = areas.below(to).is_some_and(|near| near.kind != Kind::Stack && is_accessible(near.prot) && to.saturating_sub(near.end) < GUARD_GAP);
        if area.kind != Kind::Stack || to < self.raised || area.end.saturating_sub(to) > self.limit.bytes() || crowded || (area.locked && !self.allowance.holds(areas.locked_within(&(0..u64::MAX)).saturating_add(area.start.saturating_sub(to)))) {
            return false;
        }
        if !self.memory.holds(held(areas, &EVERYWHERE, |_| true).saturating_add(area.start.saturating_sub(to))) {
            return false;
        }
        areas.extend_down(&(to..area.start));
        true
    }

    /// 内容を置くのは、ファイルを映す所だけ。
    fn fill<R: Region>(&mut self, space: &mut Space<R>, area: Area, page: u64, access: Access) -> Result<bool, Abort> {
        self.views.fill(space, area, page, access)
    }
}
