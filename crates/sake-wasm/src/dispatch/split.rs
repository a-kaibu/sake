//! 実行の統括 ([`super`]) が使う作り直し: 持ち上げられない命令で始まる baseline のブロックを、最初の命令だけの
//! ブロックに分け、残りの命令が段を上がれるようにする。倍精度の形の x87 のブロックを、80 ビットの形に作り直す。

use sake_cpu::exec::{BlockLimit, Gate};
use sake_guestmem::backing::Backing;
use sake_meter::Meter;

use super::stages::{Heads, baseline, lift};
use super::{Broken, Engine, Tier, Translator};
use crate::compiler::Error as CompileError;
use crate::emit::TargetProfile;
use crate::translate::Block;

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
        let Some(block) = baseline(bus, eip, gate, single, &self.heads.get_or_insert_with(|| Heads::new(limit)).baseline, meter) else { return Ok(()) };
        self.discard(eip);
        self.stats.translated = self.stats.translated.saturating_add(1);
        self.load(bus, core::iter::once((block, Tier::Settled)), gate, meter)?;
        Ok(())
    }

    /// `eip` から最適化の段のブロックを作る (置かない)。`extended` か、その形でしか計算できない命令があれば、x87 の値を
    /// 80 ビットのまま持つ形で作り、x87 を触るブロックなら入口を覚える (以後 `eip` はその形で作る)。
    ///
    /// # 契約
    /// - 拒む: 持ち上げる命令が無ければ Empty、module を作れなければ Unemitted
    /// - 後: [`lift`] の形の翻訳器で作ったブロックと、その形 (80 ビットなら真)。80 ビットの形で x87 を触るなら extended に `eip` を入れる (上限に届いていれば先に空にする) @test(a_block_leaving_for_its_precision_is_rebuilt_in_the_extended_form) @test(any_cache_limits_run_the_same_as_the_reference) @test(blocks_with_wide_instructions_take_the_extended_form)
    /// - 変える: bus, meter, self.extended, self.heads, self.stats
    /// - 失敗: 変えうる bus, meter, self.extended, self.heads, self.stats — 作った段までの計測と、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, bool, &mut R) -> Result<(Block, bool), CompileError>)]
    pub(super) fn build<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, extended: bool, meter: &mut R) -> Result<(Block, bool), CompileError> {
        let limit = self.profile.block_limit;
        let (block, extended) = lift(bus, eip, gate, self.heads.get_or_insert_with(|| Heads::new(limit)), extended, &mut self.stats, meter)?;
        if extended && block.sync.x87 {
            if self.extended.len() >= self.limits.blocks {
                self.extended.clear();
            }
            self.extended.insert(eip);
        }
        Ok((block, extended))
    }

    /// 置いてあるブロックを、同じ先頭の最適化の段のブロック `block` に替える。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `block` が上限より大きければ何も変えず `false`。他は古いブロックを捨てて `block` を置き、最適化の段へ上げた数を足して `true` @test(optimized_blocks_run_the_same_as_the_reference) @test(a_block_leaving_for_its_precision_is_rebuilt_in_the_extended_form)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由
    pub(super) fn replace<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, block: Block, gate: Option<Gate>, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if block.wasm.len() > self.limits.bytes {
            return Ok(false);
        }
        self.discard(block.start);
        self.stats.optimized = self.stats.optimized.saturating_add(1);
        self.load(bus, core::iter::once((block, Tier::Optimized)), gate, meter)?;
        Ok(true)
    }

    /// 倍精度の形で作った x87 のブロックを、値を 80 ビットのまま持つ形に作り直す (以後 `eip` はいつもその形で作る)。
    ///
    /// # 契約
    /// - 前: 先頭 `eip` のブロックは x87 を触る最適化の段のブロック @caller
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: 80 ビットの形で作る入口でなければ、入口を覚えて作り直す (上限より大きければ倍精度の形のまま)。覚えた入口なら何も変えない @test(a_block_leaving_for_its_precision_is_rebuilt_in_the_extended_form)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.extended, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.extended, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, &mut R) -> Result<(), Broken<E::Error>>)]
    pub(super) fn extend<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if self.extended.contains(&eip) {
            return Ok(());
        }
        // 走っている間に命令が書き換わっていれば、別の命令のブロックになるか作れない (古いブロックは次に入るときに捨てる)。
        let Ok((block, _)) = self.build(bus, eip, gate, true, meter) else { return Ok(()) };
        if self.replace(bus, block, gate, meter)? {
            self.stats.translated = self.stats.translated.saturating_add(1);
        }
        Ok(())
    }
}
