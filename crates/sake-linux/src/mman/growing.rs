//! 触れた番地までのスタックの伸び。

use sake_guestmem::region::Region;
use sake_linux_core::limits::{MemoryLimit, StackLimit};
use sake_linux_core::memory_lock::Allowance;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, KernelPage, Kind};
use sake_process::demand::Growth;
use sake_process::space::{PAGE_BYTES, Space, is_accessible};
use kome::Access;

use super::GUARD_GAP;
use super::limited::{EVERYWHERE, held};

/// ページのバイト数。
const PAGE_LEN: usize = 0x1000;
const _: () = assert!(PAGE_BYTES == 0x1000);

/// スタックの伸びと、カーネルが置くページの内容。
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
    /// カーネルの命令のページの先頭に置く命令。
    pub(super) entry: &'static [u8],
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

    /// カーネルが置くページとファイルを映す所に、触れたところで内容を置く。命令の区画の先頭のページは戻る命令で始まり、他は 0。
    ///
    /// # 契約
    /// - 後: カーネルが置くページかファイルを映す所なら内容を置いて真、他は偽 @test(handlers_run_like_linux)
    fn fill<R: Region>(&mut self, space: &mut Space<R>, area: Area, page: u64, access: Access) -> Result<bool, Abort> {
        // (他の内容を持つ所は、ファイルを映す所だけ)
        let Kind::Kernel(kind) = area.kind else { return self.views.fill(space, area, page, access) };
        let mut contents = if kind == KernelPage::Code && page == area.start { self.entry.to_vec() } else { Vec::new() };
        contents.resize(PAGE_LEN, 0);
        space.place(&(page..page.saturating_add(PAGE_BYTES)), area.prot, &contents)?.map_err(Abort::Limit)?;
        Ok(true)
    }
}
