//! 32 ビットの翻訳の保存 ([`crate::shelf`] の保存の形)。

use sake_cpu::segment::Empty;
use sake_save::Save;

use super::{Content, Engine, Tier, Translator};
use crate::abi::{Span, Sync};
use crate::compiler::Shape;
use crate::shelf::{Build, Keep, Refused};
use crate::translate::Block;

/// 保存する形。
#[derive(Save)]
pub(super) struct Form32 {
    start: u32,
    end: u32,
    insts: usize,
    bytes: u32,
    callees: Vec<(u32, u32)>,
    wasm: Vec<u8>,
    joined: Vec<u32>,
    simd: bool,
    x87: bool,
    /// 最適化の段の x87 の形 (baseline のままのブロックは `None`)。
    shape: Option<u8>,
    empty: (bool, bool),
}

const fn shape_number(shape: Shape) -> u8 {
    match shape {
        Shape::Double => 0,
        Shape::Single => 1,
        Shape::Extended => 2,
    }
}

const fn numbered_shape(number: u8) -> Shape {
    match number {
        0 => Shape::Double,
        1 => Shape::Single,
        2..=u8::MAX => Shape::Extended,
    }
}

impl Keep<u32> for Content {
    type Form = Form32;

    /// 走った回数を数えている baseline のブロックは保存しない。
    fn form(&self) -> Option<Form32> {
        let shape = match self.tier {
            Tier::Baseline(_) => return None,
            Tier::Settled => None,
            Tier::Optimized(shape) => Some(shape_number(shape)),
        };
        let Block { start, end, insts, bytes, ref callees, ref wasm, ref joined, sync } = self.block;
        let mut spans = Vec::new();
        for callee in callees {
            spans.push((callee.start, callee.bytes));
        }
        Some(Form32 { start, end, insts, bytes, callees: spans, wasm: wasm.clone(), joined: joined.clone(), simd: sync.simd, x87: sync.x87, shape, empty: (self.empty.fs, self.empty.gs) })
    }

    fn restore(saved: Form32) -> Content {
        let Form32 { start, end, insts, bytes, callees, wasm, joined, simd, x87, shape, empty } = saved;
        let mut spans = Vec::new();
        for (start, bytes) in callees {
            spans.push(Span { start, bytes });
        }
        let block = Block { start, end, insts, bytes, callees: spans, wasm, joined, sync: Sync { simd, x87 } };
        let tier = match shape {
            Some(number) => Tier::Optimized(numbered_shape(number)),
            None => Tier::Settled,
        };
        Content { block, tier, empty: Empty { fs: empty.0, gs: empty.1 } }
    }
}

impl<E: Engine> Translator<E, E::Module> {
    /// 生成するコードを決めるもの。
    fn shape(&self) -> String {
        format!("{:?}", (core::any::type_name::<E>(), self.profile))
    }

    /// 持っている翻訳のバイト列。
    ///
    /// # 契約
    /// - 後: 置き場を空にして置き場の外へ移し、[`Translator::recall`] が読めるバイト列 @test(saved_narrow_blocks_are_not_translated_again)
    pub fn keep(&mut self, build: Build) -> Vec<u8> {
        let shape = self.shape();
        self.shelf.save(build, &shape)
    }

    /// [`Translator::keep`] のバイト列のブロックを持つ。
    ///
    /// # 契約
    /// - 拒む: 形が違えば `Malformed`、別の翻訳器のものなら `OtherTranslator`。どちらも何も変えない
    /// - 後: 保存したブロックを持ち、境界と空のセグメントと頁の内容が同じ入口では翻訳せずに使う。以後の呼び出しは、持ったブロックが触る状態も写す @test(saved_narrow_blocks_are_not_translated_again)
    pub fn recall(&mut self, build: Build, bytes: &[u8]) -> Result<(), Refused> {
        let shape = self.shape();
        let mut sync = self.sync;
        self.shelf.restore(build, &shape, bytes, |content| {
            sync = sync.with(content.block.sync);
            true
        })?;
        self.sync = sync;
        Ok(())
    }
}
