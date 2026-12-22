//! 参照実行器の命令の取り出しの速い道: 最後に命令を読んだ頁が、実行できる一つの実体の区間に収まっていれば、
//! その頁の線形領域の位置を覚え、アドレス空間の世代 (頁の対応と保護) が変わるまで基準の経路をたどらずに読む。
//!
//! 内容は毎回領域から読むので、書き換えたコードもそのまま見える。覚えた位置が使えなくなるのは、頁の対応か
//! 保護が変わったときだけで、そのときは kome のアドレス空間の世代が必ず進む (実体を外すのも、外した後の回収も
//! 対応の変更を伴う)。

use kome::{Access, GuestRange, MapGen, ProcessId};

use super::{Memory, PAGE, PAGE_LAST, Transfer};
use crate::guest::len64;
use sake_cpu::exec::{self, MemFault};
use sake_isa::Addr64;

/// 最後に命令を読んだ頁。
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
    /// 参照実行器が覚えている、最後に命令を読んだ頁の番号 (アドレスを頁の大きさで割った数)。覚えていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 覚えている頁が無ければ `None`
    /// - 後: 覚えている頁の番号 @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 頁の番号はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<u64>)]
    pub fn fetch_page(&self) -> Option<u64> {
        self.backings.fetched.map(|fetched| fetched.page)
    }

    /// 命令の取り出しが覚えた頁を使えず、基準の経路をたどった回数。
    ///
    /// # 契約
    /// - 後: 基準の経路をたどった取り出しの数 @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 回数はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn fetch_walks(&self) -> u64 {
        self.backings.fetch_walks
    }

    /// 命令のバイトを `addr` から `out` の長さだけ読む。覚えた頁に収まり、対応と保護が変わっていなければ
    /// 領域から直に読み、そうでなければ基準の経路で確かめて読んでから、その頁を覚える。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか実行を許さなければ fault (`out` は書かない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: `out` の長さだけ命令のバイトを読んだ (覚えた頁でも基準の経路と同じ値) @test(accesses_are_whole_or_change_nothing)
    /// - 変える: out, self.backings, self.broken, self.fault, self.guarded, self.journal, self.region
    /// - 失敗: 変えうる self.backings, self.broken, self.fault — たどった回数と、理由か障害を覚える。`out` は書かない @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから読む
    ///
    /// 篩型で絞らない: 番地はどの値でも (無い番地は kome が答える)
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
    ///
    /// # 契約
    /// - 拒む: 長さ 0、覚えた頁が無い、範囲がその頁に収まらない、プロセスかアドレス空間の世代が違う、または領域が読めなければ偽 (`out` は書かない)
    /// - 後: 覚えた頁の位置から `out` の長さだけ読んで真
    /// - 変える: out
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えた頁と比べるだけ)
    #[flux_rs::spec(fn(&Self, Addr64, &mut [u8]) -> bool)]
    fn fetch_remembered(&self, addr: Addr64, out: &mut [u8]) -> bool {
        let Some(fetched) = self.backings.fetched else { return false };
        let start = addr.get();
        let Some(last) = start.checked_add(len64(out.len())).and_then(|end| end.checked_sub(1)) else { return false };
        if fetched.process != self.process || start >> super::PAGE_BITS != fetched.page || last >> super::PAGE_BITS != fetched.page {
            return false;
        }
        if self.kernel.map_generation(self.process).ok() != Some(fetched.map) {
            return false;
        }
        self.region.read(fetched.position.saturating_add(start & PAGE_LAST), out)
    }

    /// `addr` の頁の全体が実行できる一つの実体の区間なら、その頁と線形領域の中の位置を覚える。そうでなければ
    /// 覚えた頁を忘れる。
    ///
    /// # 契約
    /// - 後: 頁の全体が実行できる一つの実体の区間で、その内容が領域に置いてあれば、プロセス・アドレス空間の世代・頁・位置を覚える。そうでなければ覚えた頁を忘れる
    /// - 変える: self.backings
    ///
    /// 篩型で絞らない: 番地はどの値でも (無い番地は kome が答える)
    #[flux_rs::spec(fn(&mut Self, Addr64))]
    fn remember_fetch(&mut self, addr: Addr64) {
        self.backings.fetched = self.fetchable_page(addr);
    }

    /// # 契約
    /// - 拒む: 頁の全体が実行できる一つの実体の区間でないか、内容が領域に置いてないか、kome がこのプロセスを知らなければ `None`
    /// - 後: その頁の覚え
    ///
    /// 篩型で絞らない: 番地はどの値でも (無い番地は kome が答える)
    #[flux_rs::spec(fn(&Self, Addr64) -> Option<Fetched>)]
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
