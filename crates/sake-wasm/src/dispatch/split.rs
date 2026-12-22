//! 実行の統括 ([`super`]) が使う作り直し: 走った回数の届いたブロックを最適化の段で作り直し、持ち上げられない命令で始まる baseline のブロックを、最初の命令だけの
//! ブロックに分け、残りの命令が段を上がれるようにする。他の精度の形の x87 のブロックを、今の精度の形に作り直す。

use sake_cpu::exec::{BlockLimit, Gate};
use sake_guestmem::backing::Backing;
use sake_meter::Meter;

use super::stages::{Heads, baseline, lift};
use super::{Broken, Engine, Tier, Translator};
use crate::compiler::{Error as CompileError, Shape};
use crate::emit::{TargetProfile, Tiering};
use crate::translate::{Block, touches_empty};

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
    /// - 後: baseline のブロックの走った回数を数え、tier_up に届いたら最適化の段で (`shape` の形か、覚えていれば 80 ビットの形で) 作り直す。最初の命令を持ち上げなければ一命令のブロックに分ける
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.shapes, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.shapes, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<(), Broken<E::Error>>)]
    pub(super) fn count<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<(), Broken<E::Error>>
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
        let remembered = self.remembered(eip, shape);
        let built = match self.build(bus, eip, gate, remembered, meter) {
            Ok(built) => built,
            // 最初の命令を持ち上げない: その命令だけの baseline のブロックに作り直す。続きの命令は
            // 別の入口になり、数えて最適化の段へ上がれる (作り直さないと、続きも baseline のまま走る)。
            Err(CompileError::Empty(_)) => return self.split_unlifted(bus, eip, gate, meter),
            Err(CompileError::Unemitted) => return Ok(()),
        };
        self.replace(bus, built, gate, meter)?;
        Ok(())
    }

    /// 先頭 `eip` の最適化の段のブロックを作る形: 今の精度の形 `shape` か、80 ビットの形で作ると覚えていればその形。
    ///
    /// # 契約
    /// - 後: `eip` に Extended を覚えていれば Extended、他は `shape` @test(a_block_leaving_for_its_precision_is_rebuilt_for_it)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32, Shape) -> Shape)]
    pub(super) fn remembered(&self, eip: u32, shape: Shape) -> Shape {
        match self.shapes.get(&eip) {
            Some(Shape::Extended) => Shape::Extended,
            Some(Shape::Double | Shape::Single) | None => shape,
        }
    }

    /// 先頭 `eip` のブロックを `shape` の形で作った (作り直した) と覚える。
    ///
    /// # 契約
    /// - 後: shapes の `eip` が `shape` (上限 [`Limits::blocks`](super::Limits::blocks) に届いていれば先に空にする) @test(a_block_leaving_for_its_precision_is_rebuilt_for_it) @test(any_cache_limits_run_the_same_as_the_reference)
    /// - 変える: self.shapes
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&mut Self, u32, Shape) -> ())]
    fn remember(&mut self, eip: u32, shape: Shape) {
        if self.shapes.len() >= self.limits.blocks {
            self.shapes.clear();
        }
        self.shapes.insert(eip, shape);
    }

    /// `eip` から最適化の段のブロックを `shape` の形で作る (置かない)。その形で計算できない命令があれば、x87 の値を
    /// 80 ビットのまま持つ形で作る。80 ビットの形で x87 を触るブロックなら入口を覚える (以後 `eip` はその形で作る)。
    ///
    /// # 契約
    /// - 拒む: 持ち上げる命令が無ければ Empty、module を作れないか、空のセグメントに触れうる命令があれば Unemitted
    /// - 後: [`lift`] の形の翻訳器で作ったブロックと、その形。Extended で x87 を触るなら shapes に覚える @test(a_block_leaving_for_its_precision_is_rebuilt_for_it) @test(any_cache_limits_run_the_same_as_the_reference) @test(blocks_with_wide_instructions_take_the_extended_form)
    /// - 変える: bus, meter, self.shapes, self.heads, self.stats
    /// - 失敗: 変えうる bus, meter, self.shapes, self.heads, self.stats — 作った段までの計測と、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<(Block, Shape), CompileError>)]
    pub(super) fn build<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<(Block, Shape), CompileError> {
        let limit = self.profile.block_limit;
        if touches_empty(bus, eip, gate, self.empty, limit) {
            return Err(CompileError::Unemitted);
        }
        let (block, shape) = lift(bus, eip, gate, self.heads.get_or_insert_with(|| Heads::new(limit)), shape, &mut self.stats, meter)?;
        if shape == Shape::Extended && block.sync.x87 {
            self.remember(eip, shape);
        }
        Ok((block, shape))
    }

    /// 置いてあるブロックを、同じ先頭の最適化の段の、`shape` の形のブロック `block` に替える。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `block` が上限より大きければ何も変えず `false`。他は古いブロックを捨てて `block` を置き、最適化の段へ上げた数を足して `true` @test(optimized_blocks_run_the_same_as_the_reference) @test(a_block_leaving_for_its_precision_is_rebuilt_for_it)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.hand, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由
    pub(super) fn replace<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, (block, shape): (Block, Shape), gate: Option<Gate>, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if block.wasm.len() > self.limits.bytes {
            return Ok(false);
        }
        self.discard(block.start);
        self.stats.optimized = self.stats.optimized.saturating_add(1);
        self.load(bus, core::iter::once((block, Tier::Optimized(shape))), gate, meter)?;
        Ok(true)
    }

    /// 参照実行器へ抜けたブロック (先頭 `eip`) が、今の制御語で計算できない形の x87 のブロックなら、作り直す形。
    ///
    /// # 契約
    /// - 拒む: 先頭 `eip` のブロックが無いか、最適化の段の x87 を触るブロックでないか、Extended か `wanted` の形なら `None`
    /// - 後: 今の制御語で計算できる形 `wanted` @test(a_block_leaving_for_its_precision_is_rebuilt_for_it)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32, Shape) -> Option<Shape>)]
    pub(super) fn unfit(&self, eip: u32, wanted: Shape) -> Option<Shape> {
        let entry = self.blocks.get(&eip)?;
        match entry.tier {
            Tier::Optimized(made @ (Shape::Double | Shape::Single)) => (made != wanted && entry.block.sync.x87).then_some(wanted),
            Tier::Optimized(Shape::Extended) | Tier::Baseline(_) | Tier::Settled => None,
        }
    }

    /// 今の制御語で計算できない形の x87 のブロックを、計算できる形 `shape` に作り直す。前に作り直したことのある入口は、精度が
    /// 行き来しているので、どの精度も計算する 80 ビットの形にする (以後 `eip` はいつもその形で作る)。
    ///
    /// # 契約
    /// - 前: 先頭 `eip` のブロックは x87 を触る最適化の段のブロックで、Extended でも `shape` でもない形 @caller
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: 覚えていない入口なら `shape` を覚えてその形に、一度作り直した入口なら Extended に作り直す (上限より大きければ前の形のまま)。Extended を覚えた入口なら何も変えない @test(a_block_leaving_for_its_precision_is_rebuilt_for_it)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.shapes, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.warm, self.engine, self.shapes, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<(), Broken<E::Error>>)]
    pub(super) fn reshape<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let shape = match self.shapes.get(&eip) {
            Some(Shape::Extended) => return Ok(()),
            Some(Shape::Double | Shape::Single) => Shape::Extended,
            None => shape,
        };
        self.remember(eip, shape);
        // 走っている間に命令が書き換わっていれば、別の命令のブロックになるか作れない (古いブロックは次に入るときに捨てる)。
        let Ok(built) = self.build(bus, eip, gate, shape, meter) else { return Ok(()) };
        if self.replace(bus, built, gate, meter)? {
            self.stats.translated = self.stats.translated.saturating_add(1);
        }
        Ok(())
    }
}
