//! 64 ビットの CPU から見たメモリ。32 ビットの CPU と同じ kome の対応・実体・見張り・書き込みの数を通し、違うのは番地の
//! 幅だけ。速い経路の表は、64 ビットの番地で引くもの ([`super::table::Word`]) を使う。

use sake_cpu::exec::{Access, Bus, MemFault};
use sake_isa::Addr64;

use super::{Memory, Transfer};

/// 32 ビットの番地を、kome へ渡す 64 ビットの番地にする。
///
/// # 契約
/// - 後: 同じ値の番地
///
/// 篩型で絞らない: 番地はどの値でも (幅を広げるだけ)
#[flux_rs::spec(fn(u32) -> Addr64)]
pub(super) fn wide(addr: u32) -> Addr64 {
    Addr64::new(u64::from(addr))
}

/// 32 ビットの CPU へ返す失敗。32 ビットの空間の終わりを越えた失敗は、最後の番地の失敗とする。
///
/// # 契約
/// - 後: 番地だけを 32 ビットにした同じ失敗 @test(accesses_are_whole_or_change_nothing)
pub(super) fn narrow(fault: MemFault<Addr64>) -> MemFault {
    MemFault { addr: u32::try_from(fault.addr.get()).unwrap_or(u32::MAX), access: fault.access, cause: fault.cause }
}

impl Bus<Addr64> for Memory<'_> {
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか読めなければ、最初に触れられない番地の fault (`out` は書かない) @test(wide_accesses_are_whole_or_change_nothing)
    /// - 後: `out` の長さだけ読んだ @test(wide_accesses_are_whole_or_change_nothing)
    /// - 変える: out, self.backings, self.broken, self.fault, self.guarded, self.journal, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。`out` は書かない @test(wide_accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから読む
    ///
    /// 篩型で絞らない: 番地はどの値でも (無い番地は kome が答える)
    #[flux_rs::spec(fn(&mut Self, Addr64, &mut [u8]) -> Result<(), MemFault<Addr64>>)]
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        if self.through_table::<u64>(addr.get(), out.len(), kome::Access::Read, &mut Transfer::Load(&mut *out)) {
            return Ok(());
        }
        self.walk(addr, out.len(), Access::Read, Transfer::Probe)?;
        self.walk(addr, out.len(), Access::Read, Transfer::Load(out))?;
        self.remember::<u64>(addr.get(), out.len(), false);
        Ok(())
    }

    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか実行できなければ、最初に触れられない番地の fault (`out` は書かない) @test(wide_accesses_are_whole_or_change_nothing)
    /// - 後: `out` の長さだけ命令のバイトを読んだ @test(wide_accesses_are_whole_or_change_nothing)
    /// - 変える: out, self.backings, self.broken, self.fault, self.guarded, self.journal, self.region
    /// - 失敗: 変えうる self.backings, self.broken, self.fault — たどった回数と、理由か障害を覚える。`out` は書かない @test(wide_accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (無い番地は kome が答える)
    #[flux_rs::spec(fn(&mut Self, Addr64, &mut [u8]) -> Result<(), MemFault<Addr64>>)]
    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.fetch_code(addr, out)
    }

    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか書けなければ、最初に触れられない番地の fault (何も書かない) @test(wide_accesses_are_whole_or_change_nothing)
    /// - 後: `data` を全て書き、頁の書き込みを数えた @test(wide_accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。内容は変えない @test(wide_accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから書く
    ///
    /// 篩型で絞らない: 番地はどの値でも (無い番地は kome が答える)
    #[flux_rs::spec(fn(&mut Self, Addr64, &[u8]) -> Result<(), MemFault<Addr64>>)]
    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        if self.through_table::<u64>(addr.get(), data.len(), kome::Access::Write, &mut Transfer::Store(data)) {
            return Ok(());
        }
        self.walk(addr, data.len(), Access::Write, Transfer::Probe)?;
        self.walk(addr, data.len(), Access::Write, Transfer::Store(data))?;
        self.remember::<u64>(addr.get(), data.len(), true);
        Ok(())
    }
}
