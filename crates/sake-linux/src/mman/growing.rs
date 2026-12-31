//! 下へ伸びるスタック。

use kome::Access;
use sake_guestmem::region::Region;
use sake_linux_core::limits::StackLimit;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind};
use sake_process::demand::Growth;
use sake_process::space::{Space, is_accessible};

use super::{GUARD_GAP, ProcessMemory};

/// スタックの伸び。
pub(super) struct Growing {
    /// 伸びられる最も低い番地。
    pub(super) raised: u64,
    /// 伸びられる大きさ。
    pub(super) limit: StackLimit,
}

impl Growth for Growing {
    /// スタック `area` を、すぐ下の空きの `to` まで伸ばす。伸ばせたかを返す。
    ///
    /// # 契約
    /// - 後: 下へ伸びる範囲で、大きさの上限と下の隙間を守れるなら、`to` まで伸ばして真 @test(faults_end_with_the_same_signal_as_linux)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, areas: &mut Areas, area: Area, to: u64) -> bool {
        let crowded = areas.below(to).is_some_and(|near| near.kind != Kind::Stack && is_accessible(near.prot) && to.saturating_sub(near.end) < GUARD_GAP);
        if area.kind != Kind::Stack || to < self.raised || area.end.saturating_sub(to) > self.limit.bytes() || crowded {
            return false;
        }
        areas.extend_down(&(to..area.start));
        true
    }

    /// 内容を置く所は無い。
    fn fill<R: Region>(&mut self, _: &mut Space<R>, _: Area, _: u64, _: Access) -> Result<bool, Abort> {
        Ok(false)
    }
}

impl<R> ProcessMemory<'_, R> {
    /// これから使うスタックの大きさを `limit` までにする。
    pub(crate) const fn bound_stack(&mut self, limit: StackLimit) {
        self.layout.stack_limit = limit;
    }
}
