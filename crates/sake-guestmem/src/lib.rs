//! ゲストのメモリの約束: 頁の大きさ、ゲストのメモリの内容を置く領域、頁の世代と速い経路の表。
//!
//! 実行時 (sake) と翻訳器 (sake-wasm) が共に使う。どちらにも依存しないので、実行時は翻訳器を知らずに
//! メモリを実装でき、翻訳器は実行時を知らずにメモリを読む。頁の大きさはここだけで決める。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

use core::fmt::Debug;
use core::hash::Hash;

use sake_isa::Addr64;

pub mod backing;
pub mod region;
pub mod tlb;

/// 頁の大きさのビット数。
pub const PAGE_BITS: u32 = 12;
/// 頁の大きさ (バイト)。
pub const PAGE: u32 = 1 << PAGE_BITS;
const _: () = assert!(PAGE == 0x1000, "x86 の頁は 4 KiB");

/// 頁の番号の数 (32 ビットの番地を [`PAGE`] で割った数)。
pub const PAGES: u32 = 1 << (32 - PAGE_BITS);

/// 頁の番号 (番地を [`PAGE`] で割った値、[`PAGES`] 未満)。番号が範囲の中にあることを篩型の不変条件が守る
/// (範囲の外の番号を作れない)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(n < 1048576)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Page(#[flux_rs::field(u32[n])] u32);

impl Page {
    /// 番地 `addr` を含む頁。
    ///
    /// # 契約
    /// - 後: `addr` を [`PAGE`] で割った番号の頁 @flux @test(a_loop_over_data_takes_the_fast_path)
    #[flux_rs::sig(fn(addr: u32) -> Page[addr / 4096])]
    #[must_use]
    pub const fn of(addr: u32) -> Page {
        Page(addr / PAGE)
    }

    /// 番号 `number` の頁。範囲の外 ([`PAGES`] 以上) なら `None`。
    ///
    /// # 契約
    /// - 拒む: [`PAGES`] 以上なら `None` @flux
    /// - 後: 番号 `number` の頁 @flux @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    #[flux_rs::sig(fn(number: u32) -> Option<Page[number]>)]
    #[must_use]
    pub const fn numbered(number: u32) -> Option<Page> {
        if number < PAGES { Some(Page(number)) } else { None }
    }

    /// 頁の番号。
    ///
    /// # 契約
    /// - 後: 頁の番号 ([`PAGES`] 未満) @flux @test(a_loop_over_data_takes_the_fast_path)
    #[flux_rs::sig(fn(Page[@n]) -> u32[n])]
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }

    /// 先頭の番地。
    ///
    /// # 契約
    /// - 後: 頁の先頭の番地 (番号 × [`PAGE`]) @test(every_page_starts_at_its_number_times_the_page)
    #[must_use]
    pub const fn start(self) -> u32 {
        self.0.wrapping_mul(PAGE)
    }

    /// 次の頁 (最後の頁の次は最初の頁。番地は 32 ビットで回る)。
    ///
    /// # 契約
    /// - 後: 番号が一つ大きい頁 (最後の頁なら番号 0 の頁) @flux @test(a_loop_over_data_takes_the_fast_path)
    #[flux_rs::sig(fn(Page[@n]) -> Page[if n + 1 < 1048576 { n + 1 } else { 0 }])]
    #[must_use]
    pub const fn next(self) -> Page {
        match self.0.checked_add(1) {
            Some(next) if next < PAGES => Page(next),
            Some(_) | None => Page(0),
        }
    }
}

/// 番地の型 `A` の頁の番号。
pub trait PageOf<A>: Copy + Debug + Ord + Hash {
    /// 番地 `addr` を含む頁。
    ///
    /// # 契約
    /// - 後: `addr` を [`PAGE`] で割った番号の頁 @test(wide_pages_hold_their_addresses)
    fn holding(addr: A) -> Self;
    /// 次の頁 (最後の頁の次は最初の頁)。
    ///
    /// # 契約
    /// - 後: 番号が一つ大きい頁 (最後の頁なら番号 0 の頁) @test(wide_pages_hold_their_addresses)
    #[must_use]
    fn after(self) -> Self;
}

impl PageOf<u32> for Page {
    ///
    /// 篩型で絞らない: 番地はどの値でも
    fn holding(addr: u32) -> Page {
        Page::of(addr)
    }

    fn after(self) -> Page {
        self.next()
    }
}

/// 64 ビットの番地の頁の番号 (番地を [`PAGE`] で割った値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WidePage(u64);

/// 64 ビットの番地の頁の、最後の番号。
const LAST_WIDE_PAGE: u64 = u64::MAX >> PAGE_BITS;

impl WidePage {
    /// 先頭の番地。
    ///
    /// # 契約
    /// - 後: 頁の先頭の番地 (番号 × [`PAGE`]) @test(wide_pages_hold_their_addresses)
    #[must_use]
    pub const fn start(self) -> Addr64 {
        Addr64::new(self.0 << PAGE_BITS)
    }
}

impl PageOf<Addr64> for WidePage {
    fn holding(addr: Addr64) -> WidePage {
        WidePage(addr.get() >> PAGE_BITS)
    }

    fn after(self) -> WidePage {
        WidePage(if self.0 == LAST_WIDE_PAGE { 0 } else { self.0.saturating_add(1) })
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, PageOf, WidePage};
    use sake_isa::Addr64;

    #[test]
    fn every_page_starts_at_its_number_times_the_page() {
        for (number, start) in (0..=u32::MAX).step_by(0x1000).enumerate() {
            let page = Page::holding(start | 0xFFF);
            assert_eq!((usize::try_from(page.number()), page.start()), (Ok(number), start));
        }
    }

    #[test]
    fn wide_pages_hold_their_addresses() {
        for (addr, start) in [(0, 0), (0xFFF, 0), (0x7_0000_1000, 0x7_0000_1000), (0x7_0000_1FFF, 0x7_0000_1000), (u64::MAX, 0xFFFF_FFFF_FFFF_F000)] {
            let page = WidePage::holding(Addr64::new(addr));
            assert_eq!(page.start().get(), start);
            assert_eq!(page.after().start().get(), start.wrapping_add(0x1000));
            assert_eq!(page.after(), WidePage::holding(Addr64::new(start.wrapping_add(0x1000))));
        }
        assert_eq!((Page::holding(0x1FFF), Page::holding(u32::MAX).after()), (Page::of(0x1000), Page::of(0)));
    }
}
