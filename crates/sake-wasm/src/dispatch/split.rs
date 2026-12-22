//! 実行の統括 ([`super`]) が使う作り直し: 走った回数の届いたブロックを最適化の段で作り直し、持ち上げられない命令で始まる baseline のブロックを、最初の命令だけの
//! ブロックに分け、残りの命令が段を上がれるようにする。

use sake_cpu::exec::{BlockLimit, Gate};
use sake_guestmem::backing::Backing;
use sake_meter::Meter;

use super::stages::{Heads, baseline, lift};
use super::{Broken, Engine, Tier, Translator};
use crate::compiler::Error as CompileError;
use crate::emit::{TargetProfile, Tiering};

impl<E, M> Translator<E, M> {
    /// 先頭 `eip` の baseline のブロックを、最初の命令だけのブロックに作り直す (以後は数えない)。
    /// 既に一つの命令のブロックなら、そのまま。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: 先頭 `eip` の二命令以上の baseline のブロックを、最初の命令だけのブロックに作り直す (以後は数えない) @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, &mut R) -> Result<(), Broken<E::Error>>)]
    pub(super) fn split_unlifted<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if self.blocks.get(&eip).is_none_or(|entry| entry.block.insts <= 1) {
            return Ok(());
        }
        let single = TargetProfile { block_limit: BlockLimit::ONE, ..self.profile };
        let limit = self.profile.block_limit;
        let Some(block) = baseline(bus, eip, gate, self.empty, single, &self.heads.get_or_insert_with(|| Heads::new(limit)).baseline, meter) else { return Ok(()) };
        self.discard(eip);
        self.stats.translated = self.stats.translated.saturating_add(1);
        self.load(bus, core::iter::once((block, Tier::Settled)), gate, meter)?;
        Ok(())
    }

    /// 走った回数を数え、`tier_up` に届いた baseline のブロックを最適化の段で作り直す。持ち上げる
    /// 命令が一つも無ければ、そのブロックは baseline のまま (以後は数えない)。
    ///
    /// # 契約
    /// - 前: 先頭 `eip` のブロックの境界と世代は確かめてある @caller
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: baseline のブロックの走った回数を数え、tier_up に届いたら最適化の段で作り直す。最初の命令を持ち上げなければ一命令のブロックに分ける
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, &mut R) -> Result<(), Broken<E::Error>>)]
    pub(super) fn count<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let threshold = match self.profile.tiering {
            Tiering::After(threshold) => threshold,
            Tiering::Baseline | Tiering::Direct => return Ok(()),
        };
        let Some(entry) = self.blocks.get_mut(&eip) else { return Ok(()) };
        let Tier::Baseline(runs) = entry.tier else { return Ok(()) };
        let runs = runs.saturating_add(1);
        if runs < threshold {
            entry.tier = Tier::Baseline(runs);
            return Ok(());
        }
        entry.tier = Tier::Settled;
        let (limit, empty) = (self.profile.block_limit, self.empty);
        let block = match lift(bus, eip, gate, empty, &self.heads.get_or_insert_with(|| Heads::new(limit)).optimized, &mut self.stats, meter) {
            Ok(block) => block,
            // 最初の命令を持ち上げない: その命令だけの baseline のブロックに作り直す。続きの命令は
            // 別の入口になり、数えて最適化の段へ上がれる (作り直さないと、続きも baseline のまま走る)。
            Err(CompileError::Empty(_)) => return self.split_unlifted(bus, eip, gate, meter),
            Err(CompileError::Unemitted) => return Ok(()),
        };
        if block.wasm.len() > self.limits.bytes {
            return Ok(());
        }
        self.discard(eip);
        self.stats.optimized = self.stats.optimized.saturating_add(1);
        self.load(bus, core::iter::once((block, Tier::Optimized)), gate, meter)?;
        Ok(())
    }
}
