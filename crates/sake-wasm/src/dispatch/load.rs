//! 翻訳したブロックをまとめて読み込む: もうすぐ翻訳する冷たい入口を一緒に翻訳し ([`Translator::add_warm`])、
//! 一つの module にまとめて実行器へ渡す ([`Translator::load`]、[`crate::batch`])。

use sake_cpu::exec::Gate;
use sake_guestmem::backing::Backing;
use sake_meter::Meter;

use super::{Broken, Content, Engine, Tier, Translator};
use crate::compiler::Shape;

/// 一つの module にまとめて読み込むブロックの数の上限。V8 の module ごとの固定費は 16 個ほどまとめるとほぼ
/// 分け合いきる (docs/measurements.md「ブロックをまとめて読み込む」)。
pub const BATCH_MOST: usize = 16;

impl<E, M> Translator<E, M> {
    /// もうすぐ翻訳する冷たい入口 (warm) を、最適化の段で翻訳できる限り `batch` に足す (一緒に一つの module へ
    /// まとめて読み込む)。足した入口は数えるのをやめる。最適化の段で翻訳できない入口は warm から外し、自分の回数が
    /// translate_after に届いたときに一つで翻訳する。まとめるのは [`BATCH_MOST`] 個まで、Wasm のバイト数の合計が
    /// 上限まで (翻訳する入口は数えるのをやめた時に warm から外れている)。
    ///
    /// # 契約
    /// - 後: warm の入口を番地の順に、batch が BATCH_MOST 個になるまで最適化の段で `shape` の形で翻訳し、バイト数の合計が limits.bytes 以下に収まるものを batch に足して cold と warm から外す。翻訳できない入口と、`shape` でない形になる入口 (覚えているか、作って分かった) は warm から外す (cold には残る) @test(warm_entries_are_loaded_in_one_module) @test(a_batch_holds_at_most_batch_most_blocks) @test(random_programs_run_the_same_when_batched)
    /// - 変える: bus, meter, self.shapes, self.heads, self.shelf, batch
    pub(super) fn add_warm<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, gate: Option<Gate>, shape: Shape, batch: &mut Vec<Content>, meter: &mut R) {
        let mut bytes: usize = batch.iter().map(|content| content.block.wasm.len()).sum();
        while batch.len() < BATCH_MOST {
            let Some(next) = self.shelf.cold.pop_warm() else { break };
            // もう一緒に読み込む領域の中のブロック (領域の外から入る回数が届いたときに翻訳する)。
            if batch.iter().any(|content| content.block.joined.contains(&next)) {
                continue;
            }
            // 80 ビットの形で作る入口は頭が違い、他の形の module に入らない (自分の回数が届いたときに翻訳する)。
            if self.remembered(next, shape) != shape {
                continue;
            }
            let Ok((block, made)) = self.build(bus, next, gate, shape, meter) else { continue };
            if made != shape {
                continue;
            }
            let Some(total) = bytes.checked_add(block.wasm.len()).filter(|total| *total <= self.shelf.blocks.limits().bytes) else { continue };
            bytes = total;
            self.shelf.cold.forget(next);
            batch.push(Content { block, tier: Tier::Optimized(shape) });
        }
    }

    /// `batch` のブロックを一つの module にまとめて読み込み、それぞれを置く (上限に届くなら先に表を空にする)。
    /// 先頭のブロックを置けなければ `false`。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: 上限に届くなら先に空にし、`batch` を一つの module にまとめて一度だけ読み込み、それぞれのブロックを置く。先頭を置けなければ `false`。どれかが XMM を触るなら、以後の呼び出しは XMM と MXCSR も写す。x87 を触るなら、以後の呼び出しは x87 の状態も写す @test(warm_entries_are_loaded_in_one_module)
    /// - 変える: bus, meter, self.shelf, self.sync
    /// - 失敗: 変えうる bus, meter, self.shelf, self.sync — 上限で空にした置き場と実行器の失敗の理由
    pub(super) fn load<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, batch: Vec<Content>, gate: Option<Gate>, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        for content in &batch {
            self.sync = self.sync.with(content.block.sync);
        }
        self.shelf.load(bus, batch, gate, meter).map_err(Broken::Engine)
    }

    /// 一つのブロックを読み込んで置く ([`Translator::load`])。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `content` だけの module を読み込んで置く。置けなければ `false` @test(every_run_matches_the_reference_from_cold_to_optimized)
    /// - 変える: bus, meter, self.shelf, self.sync
    /// - 失敗: 変えうる bus, meter, self.shelf, self.sync — 上限で空にした置き場と実行器の失敗の理由
    pub(super) fn load_one<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, content: Content, gate: Option<Gate>, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.load(bus, vec![content], gate, meter)
    }
}
