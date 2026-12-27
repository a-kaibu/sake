//! 他のプロセスのメモリの関数 ([`crate::win::kernel32::othermem`]) が触れる前に見る、ページの見え方と、留めること。

use sake_geom::Span;
use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::memory::regions::Region;
use super::{HIGH_END, HIGH_FIRST, PAGE_GUARD, PageProtect, Pages, USER_LIMIT};
use crate::end::End;
use crate::guest::{PAGE, Va, align_down};
use crate::win::{Env, Windows};
use kome::MapSource;

/// 触れずに見た、番地のページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// 利用者の範囲の外で、`VirtualQuery` も答えない番地。
    Outside,
    /// 確定していないページ。
    Empty,
    /// 確定したページ: `PAGE_*` と、同じ見え方の続く終わり。
    Page {
        /// `PAGE_*`。
        protect: u32,
        /// 同じ見え方の続く終わり。
        end: u32,
    },
}

impl Windows {
    /// 番地 `addr` のページ。
    ///
    /// # 契約
    /// - 拒む: マッピングが 32 ビットに収まらないか、`PAGE_*` に無い権限なら `End`
    /// - 後: 確定したページならその `PAGE_*` と、見え方の変わる番地か確保の終わり。予約だけか何も無ければ [`Look::Empty`]、`VirtualQuery` が INVALID_PARAMETER で断る番地なら [`Look::Outside`] @test(sake::guests othermem::the_default_host_matches_windows) @test(sake::guests pagemarks::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(in crate::win) fn look(&self, env: &Env<'_>, addr: u32) -> Result<Look, End> {
        if (HIGH_FIRST..HIGH_END).contains(&addr) {
            return Ok(Look::Empty);
        }
        if addr > USER_LIMIT {
            return Ok(Look::Outside);
        }
        let page = align_down(addr, sake_mem::guest::To(PAGE));
        let Some(mapping) = env.kernel.mapping_at(self.core.process, Va::new(page).kome())? else { return Ok(Look::Empty) };
        if matches!(mapping.source(), MapSource::Reserved) {
            return Ok(Look::Empty);
        }
        let (protect, end) = match self.allocation_of(addr) {
            Some((base, allocation)) => {
                let (protect, len) = self.same_run(env, Pages { first: page, end: Region { base, len: allocation.len }.pages().end })?;
                (protect, Region { base: page, len }.pages().end)
            }
            None => self.mapping_run(env, page, USER_LIMIT.wrapping_add(1))?,
        };
        Ok(protect.map(|protect| Look::Page { protect, end }).absent(Absent::Omitted, Look::Empty))
    }

    /// `addr` から `size` バイトが、全て確定した、見張りの無い、読めるページにあるか (触れないので見張りは外れない)。
    ///
    /// # 契約
    /// - 拒む: [`Windows::look`] の拒むもの
    /// - 後: 全てのページが確定していて、見張りも PAGE_NOACCESS も無く、範囲が空間の終わりを越えなければ真 @test(sake::guests othermem::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(in crate::win) fn readable(&self, env: &Env<'_>, addr: u32, size: u32) -> Result<bool, End> {
        let Some(pages) = Pages::covering(Span { start: addr, len: size }) else { return Ok(false) };
        let mut at = pages.first;
        while at < pages.end {
            let Look::Page { protect, end } = self.look(env, at)? else { return Ok(false) };
            if protect & PAGE_GUARD != 0 || protect == PageProtect::NoAccess.value() {
                return Ok(false);
            }
            at = end;
        }
        Ok(true)
    }

    /// `addr` から `size` バイトのページを留める。
    ///
    /// # 契約
    /// - 拒む: 範囲が空間の終わりを越えるか、一度に留められる数を超えるなら、何も留めずに偽
    /// - 後: 範囲のページは全て留めたページ @test(sake::guests othermem::the_default_host_matches_windows)
    /// - 変える: self.own.kernel32
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> bool)]
    pub(in crate::win) fn lock_pages(&mut self, addr: u32, size: u32) -> bool {
        Pages::covering(Span { start: addr, len: size }).is_some_and(|pages| self.own.kernel32.page_marks.lock(pages))
    }

    /// `addr` から `size` バイトのページを留めるのをやめる。
    ///
    /// # 契約
    /// - 拒む: 範囲が空間の終わりを越えるか、留めていないページがあれば、何も変えずに偽
    /// - 後: 範囲のページは全て留めたページではない @test(sake::guests othermem::the_default_host_matches_windows)
    /// - 変える: self.own.kernel32
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> bool)]
    pub(in crate::win) fn unlock_pages(&mut self, addr: u32, size: u32) -> bool {
        Pages::covering(Span { start: addr, len: size }).is_some_and(|pages| self.own.kernel32.page_marks.unlock(pages))
    }
}
