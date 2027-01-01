//! 置いたブロックの破棄と、数や段の問い合わせ。

use sake_cpu::exec::{BlockLimit, Gate};
use sake_meter::Meter;
use crate::compiler::{Error as CompileError, Shape};
use crate::emit::{TargetProfile, Tiering};
use sake_guestmem::backing::Backing;
use super::stages::{Heads, baseline};
use super::*;

impl<E, M> Translator<E, M> {
    /// 置いているブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、置いているブロックを全て捨てて module を実行器へ返し、冷たい入口の数と 80 ビットの形で作る入口も忘れる @test(another_memory_with_the_same_generations_is_translated_again)
    pub fn forget(&mut self)
    where
        E: Engine<Module = M>,
    {
        self.shelf.forget();
        self.shapes.clear();
    }

    /// `eip` から翻訳して置く。翻訳できない・上限より大きいなら `false`。
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<bool, Broken<E::Error>>)]
    pub(super) fn place<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if self.shelf.blocks.limits().blocks == 0 {
            return Ok(false);
        }
        let remembered = self.remembered(eip, shape);
        let built = matches!(self.profile.tiering, Tiering::Direct | Tiering::Adaptive).then(|| self.build(bus, eip, gate, remembered, meter));
        let profile = self.profile;
        let (head, empty) = (&self.heads.get_or_insert_with(|| Heads::new(profile)).baseline, self.empty);
        // もうすぐ翻訳する入口を一緒に読み込むのは、いまの精度の形で作ったブロックだけ (80 ビットの形の module にまとめると、
        // f64 の形で速く走る入口まで 80 ビットの形になる)。
        let shared = matches!(built, Some(Ok((_, made))) if made == shape);
        let (block, tier) = match built {
            Some(Ok((block, made))) => (Some(block), Tier::Optimized(made)),
            Some(Err(CompileError::Empty(_))) => (baseline(bus, eip, gate, empty, TargetProfile { block_limit: BlockLimit::ONE, ..self.profile }, head, meter), Tier::Settled),
            Some(Err(CompileError::Unemitted)) => (baseline(bus, eip, gate, empty, self.profile, head, meter), Tier::Settled),
            None => (baseline(bus, eip, gate, empty, self.profile, head, meter), if self.profile.tiering == Tiering::Baseline { Tier::Settled } else { Tier::Baseline(0) }),
        };
        let Some(block) = block else { return Ok(false) };
        if block.wasm.len() > self.shelf.blocks.limits().bytes {
            return Ok(false);
        }
        let mut batch = vec![Content { block, tier, empty: self.empty }];
        if shared {
            self.add_warm(bus, gate, shape, &mut batch, meter);
        }
        for content in &batch {
            self.shelf.stats.translated = self.shelf.stats.translated.saturating_add(1);
            if matches!(content.tier, Tier::Optimized(_)) {
                self.shelf.stats.optimized = self.shelf.stats.optimized.saturating_add(1);
            }
        }
        self.load(bus, batch, gate, meter)
    }

    /// 走った回数を数え、`tier_up` に届いた baseline のブロックを最適化の段で作り直す。持ち上げる
    /// 命令が一つも無ければ、そのブロックは baseline のまま (以後は数えない)。
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<(), Broken<E::Error>>)]
    pub(super) fn count<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let threshold = match self.profile.tiering {
            Tiering::After(threshold) => threshold,
            Tiering::Baseline | Tiering::Direct | Tiering::Adaptive => return Ok(()),
        };
        let Some(entry) = self.shelf.blocks.get_mut(eip).map(|entry| &mut entry.content) else { return Ok(()) };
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
}
