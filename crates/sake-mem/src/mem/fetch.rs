//! 参照実行器の命令の取り出しの速い道: 命令を読んだ頁が、実行できる一つの実体の区間に収まっていれば、
//! その頁の線形領域の位置を覚え (頁の番号で決まる枠に一つずつ)、アドレス空間の世代 (頁の対応と保護) が変わるまで基準の経路をたどらずに読む。
//!
//! 内容は毎回領域から読むので、書き換えたコードもそのまま見える。覚えた位置が使えなくなるのは、頁の対応か
//! 保護が変わったときだけで、そのときは kome のアドレス空間の世代が必ず進む (実体を外すのも、外した後の回収も
//! 対応の変更を伴う)。

use kome::{Access, GuestRange, MapGen, ProcessId};

use super::{Memory, PAGE, PAGE_LAST, Transfer};
use crate::guest::len64;
use sake_cpu::exec::{self, MemFault};
use sake_isa::Addr64;

/// 覚える頁の枠の数。呼び出しと戻りで行き来する頁が互いを追い出さないだけ持つ。
pub(super) const FETCH_PAGES: usize = 64;

/// 覚えた頁の枠。
#[derive(Clone, Copy, Debug)]
pub(super) struct FetchedPages([Option<Fetched>; FETCH_PAGES]);

impl Default for FetchedPages {
    fn default() -> FetchedPages {
        FetchedPages([None; FETCH_PAGES])
    }
}

impl FetchedPages {
    /// 頁 `page` の枠の番号。
    fn slot(page: u64) -> usize {
        let [low, ..] = page.to_le_bytes();
        usize::from(low) % FETCH_PAGES
    }

    fn of(&self, page: u64) -> Option<Fetched> {
        (*self.0.get(FetchedPages::slot(page))?).filter(|fetched| fetched.page == page)
    }
}

/// 命令を読んだ頁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fetched {
    /// 頁を読んだプロセス。
    process: ProcessId,
    /// 覚えたときのアドレス空間の世代。
    map: MapGen,
    /// 頁の番号 (アドレスを頁の大きさで割った数)。
    page: u64,
    /// 頁の先頭の、線形領域の中の位置。
    position: u64,
}

impl Memory<'_> {
    /// 参照実行器が、頁 (アドレスを頁の大きさで割った数) `page` の位置を覚えているか。
    ///
    /// # 契約
    /// - 後: 覚えていれば真 @test(accesses_are_whole_or_change_nothing)
    #[must_use]
    pub fn fetch_remembers(&self, page: u64) -> bool {
        self.backings.fetched.of(page).is_some()
    }

    /// 命令の取り出しが覚えた頁を使えず、基準の経路をたどった回数。
    ///
    /// # 契約
    /// - 後: 基準の経路をたどった取り出しの数 @test(accesses_are_whole_or_change_nothing)
    #[must_use]
    pub const fn fetch_walks(&self) -> u64 {
        self.backings.fetch_walks
    }

    /// 命令のバイトを `addr` から `out` の長さだけ読む。覚えた頁に収まり、対応と保護が変わっていなければ
    /// 領域から直に読み、そうでなければ基準の経路で確かめて読んでから、その頁を覚える。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか実行を許さなければ fault (`out` は書かない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: `out` の長さだけ命令のバイトを読んだ (覚えた頁でも基準の経路と同じ値) @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.backings, self.broken, self.fault — たどった回数と、理由か障害を覚える。`out` は書かない @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから読む
    #[flux_rs::spec(fn(&mut Self, Addr64, &mut [u8]) -> Result<(), MemFault<Addr64>>)]
    pub(super) fn fetch_code(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        if self.fetch_remembered(addr, out) {
            return Ok(());
        }
        self.backings.fetch_walks = self.backings.fetch_walks.wrapping_add(1);
        self.walk(addr, out.len(), exec::Access::Execute, Transfer::Probe)?;
        self.walk(addr, out.len(), exec::Access::Execute, Transfer::Load(&mut *out))?;
        self.remember_fetch(addr);
        Ok(())
    }

    /// 覚えた頁から読めれば読んで真。範囲が覚えた頁の外にかかる、プロセスか世代が違う、または領域が読めなければ
    /// 何もせずに偽 (呼ぶ側が基準の経路でたどる)。
    #[flux_rs::spec(fn(&Self, Addr64, &mut [u8]) -> bool)]
    fn fetch_remembered(&self, addr: Addr64, out: &mut [u8]) -> bool {
        let start = addr.get();
        let Some(fetched) = self.backings.fetched.of(start >> super::PAGE_BITS) else { return false };
        let Some(last) = start.checked_add(len64(out.len())).and_then(|end| end.checked_sub(1)) else { return false };
        if fetched.process != self.process || last >> super::PAGE_BITS != fetched.page {
            return false;
        }
        if self.kernel.map_generation(self.process).ok() != Some(fetched.map) {
            return false;
        }
        self.copy_fetched(fetched.position.saturating_add(start & PAGE_LAST), out)
    }

    /// 線形領域の位置 `at` から命令のバイトを読む。命令の窓 (15 バイト) は長さを決めた写しにして、
    /// 命令ごとに可変長の写し (memcpy の呼び出し) をしない。
    #[flux_rs::spec(fn(&Self, u64, &mut [u8]) -> bool)]
    fn copy_fetched(&self, at: u64, out: &mut [u8]) -> bool {
        if let Ok(window) = <&mut [u8; 15]>::try_from(&mut *out)
            && let Some(view) = self.region.view(at, 15)
            && let Ok(bytes) = <&[u8; 15]>::try_from(view)
        {
            *window = *bytes;
            return true;
        }
        self.region.read(at, out)
    }

    /// `addr` の頁の全体が実行できる一つの実体の区間なら、その頁と線形領域の中の位置を覚える。そうでなければ
    /// その頁の枠を空ける。
    #[flux_rs::spec(fn(&mut Self, Addr64))]
    fn remember_fetch(&mut self, addr: Addr64) {
        let page = addr.get() >> super::PAGE_BITS;
        let fetched = self.fetchable_page(addr);
        if let Some(slot) = self.backings.fetched.0.get_mut(FetchedPages::slot(page)) {
            *slot = fetched;
        }
    }

    /// その頁の覚え。
    fn fetchable_page(&self, addr: Addr64) -> Option<Fetched> {
        let first = addr.get() & !PAGE_LAST;
        let range = GuestRange::new(kome::GuestAddr::new(first), PAGE.bytes())?;
        let span = self.kernel.translate(self.process, range, Access::Execute).ok()?.ok()?;
        // translate は範囲より長い区間を返さず、短いのはマッピングの境界をまたぐとき。頁の全体が一つの区間のときだけ覚える。
        if span.bytes() != PAGE.bytes() {
            return None;
        }
        let position = self.backings.position(span.backing(), span.offset().get(), usize::try_from(PAGE.bytes()).ok()?)?;
        let map = self.kernel.map_generation(self.process).ok()?;
        Some(Fetched { process: self.process, map, page: first >> super::PAGE_BITS, position })
    }
}
