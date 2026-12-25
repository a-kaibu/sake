//! 最適化の段の作用: 読み出し・書き込み (速い経路と import)、CPU の例外 (#DE・#GP)、XMM の欄の読み書き
//! (状態の記憶の [`abi::xmm_lane`])、SSE の浮動小数点の計算 ([`float`])。

mod float;
mod guard;
mod mmx;
mod packed;
mod vector;
mod x87;

use sake_ssa::ir::{Effect, EffectId, Node, Step, Unit, Value};
use wasm_encoder::Instruction;

use super::{FIRST_VALUE, Tier, local};
use crate::abi::{self, Code, Import, Stored};
use crate::emit::at;

impl Tier<'_> {
    /// 作用 `effect` (作用 `k`、命令 `step` の中、命令の後の状態は `after`)。失敗したら命令の前の
    /// 状態で抜ける。
    ///
    /// # 契約
    /// - 前: 作用 `k` の値は計算してある @caller
    /// - 後: 作用 `effect` を速い経路で、外れたら import で行う命令を足す。失敗したら命令の前の状態 `before` で Fault で抜け、書き込みが実行中のブロックの命令を変えたら命令の後の状態 `after` で Next で抜ける
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Effect, Option<Step>, u32, Step) -> ())]
    pub(super) fn effect(&mut self, k: u32, effect: Effect, before: Option<Step>, step: u32, after: Step) {
        // 半分の局所変数を使う作用の前に、写しの方が新しい XMM を半分へ戻す (パックの計算の結果)。
        self.settle_halves(k, effect);
        match effect {
            Effect::Load { addr, width } => {
                let len = width.bytes();
                crate::fast::open(&mut self.code, crate::fast::Access::Load(width), local(self.block, addr), self.entry, self.bases);
                self.op(Instruction::LocalGet(local(self.block, addr)));
                self.konst(len);
                self.op(Instruction::Call(Import::Load.index()));
                self.exit_if(before, step, Code::Fault);
                self.konst(0);
                self.op(match width {
                    sake_cpu::Width::W8 => Instruction::I32Load8U(at(abi::SCRATCH, 0)),
                    sake_cpu::Width::W16 => Instruction::I32Load16U(at(abi::SCRATCH, 1)),
                    sake_cpu::Width::W32 => Instruction::I32Load(at(abi::SCRATCH, 2)),
                });
                crate::fast::close(&mut self.code);
                self.yielded(k);
            }
            // 受け渡しの領域へ写す (欄の読み出しがすぐ後に続く: Block::well_formed)。
            Effect::LoadWide { addr, span } => {
                crate::fast::open(&mut self.code, crate::fast::Access::LoadWide(span), local(self.block, addr), self.entry, self.bases);
                self.op(Instruction::LocalGet(local(self.block, addr)));
                self.konst(span.bytes());
                self.op(Instruction::Call(Import::Load.index()));
                self.exit_if(before, step, Code::Fault);
                crate::fast::close(&mut self.code);
            }
            // 受け渡しの領域から (組で直に読む XMM の書き込みだけが使うなら何も作らない)。
            Effect::LoadLane { of: _, lane } => {
                if self.xmm.silent.get(usize::try_from(k).unwrap_or(usize::MAX)).copied().unwrap_or(false) {
                    return;
                }
                self.konst(0);
                self.op(Instruction::I32Load(at(abi::SCRATCH.saturating_add(u32::from(lane).saturating_mul(4)), 2)));
                self.yielded(k);
            }
            Effect::StoreWide { addr, chunk } => {
                let span = chunk.span();
                // 値が XMM の半分の欄の組なら、半分の局所変数から 8 バイトずつ書く ([`super::xmm::Plan::store_halves`])。
                let halves = self.xmm.store_halves.get(usize::try_from(k).unwrap_or(usize::MAX)).copied().flatten();
                let wide = if let Some([low, high]) = halves { crate::fast::Wide::Halves([self.half_local(low), self.half_local(high)]) } else {
                    let mut lanes = [0u32; 4];
                    for (slot, lane) in lanes.iter_mut().zip(chunk.lanes()) {
                        *slot = local(self.block, *lane);
                    }
                    crate::fast::Wide::Lanes(lanes)
                };
                crate::fast::open(&mut self.code, crate::fast::Access::StoreWide(span, wide), local(self.block, addr), self.entry, self.bases);
                match halves {
                    Some(halves) => {
                        for (at, half) in (0..span.bytes()).step_by(8).zip(halves) {
                            self.konst(0);
                            self.op(Instruction::LocalGet(self.half_local(half)));
                            self.op(Instruction::I64Store(crate::fast::at_scratch(at)));
                        }
                    }
                    None => {
                        for (at_lane, lane) in (0u32..).zip(chunk.lanes()) {
                            self.konst(0);
                            self.value(*lane);
                            self.op(Instruction::I32Store(at(abi::SCRATCH.saturating_add(at_lane.saturating_mul(4)), 2)));
                        }
                    }
                }
                self.block_transfer(addr, span.bytes(), before, step, after);
                crate::fast::close(&mut self.code);
            }
            Effect::XmmLoad { xmm, lane } => self.xmm_load(k, xmm, lane),
            Effect::XmmStore { xmm, lane, value } => self.xmm_store(k, xmm, lane, value),
            // MXCSR はブロックが変えないので、入口で写した状態の記憶の値がいつも今の値。
            Effect::Mxcsr => {
                self.konst(0);
                self.op(Instruction::I32Load(at(abi::MXCSR, 2)));
                self.yielded(k);
            }
            Effect::Float(float) => self.float(k, float, before, step),
            // 待つ確かめは、すぐ後の命令の入口の確かめと同じ。
            Effect::X87Wait if self.mmx.plan.any => self.mmx_enter(before, step),
            Effect::X87Wait => self.x87_enter(before, step),
            Effect::X87(x87) => match x87.op {
                Unit::X87(op) => self.x87(k, op, x87, before, step, after),
                Unit::Mmx(op) => self.mmx(k, op, x87, before, step, after),
            },
            Effect::Store { addr, value, width } => {
                let len = width.bytes();
                crate::fast::open(&mut self.code, crate::fast::Access::Store(width, local(self.block, value)), local(self.block, addr), self.entry, self.bases);
                self.konst(0);
                self.op(Instruction::LocalGet(local(self.block, value)));
                self.op(match width {
                    sake_cpu::Width::W8 => Instruction::I32Store8(at(abi::SCRATCH, 0)),
                    sake_cpu::Width::W16 => Instruction::I32Store16(at(abi::SCRATCH, 1)),
                    sake_cpu::Width::W32 => Instruction::I32Store(at(abi::SCRATCH, 2)),
                });
                self.block_transfer(addr, len, before, step, after);
                crate::fast::close(&mut self.code);
            }
            // 例外は命令の前の状態で抜け、種類と値を受け渡しの領域に書く (解釈器の例外と同じ形)。
            Effect::Trap { when, trap } => {
                self.value(when);
                self.op(Instruction::If(wasm_encoder::BlockType::Empty));
                crate::emit::store_trap(&mut self.code, trap);
                self.exit(before, step, Code::Trap);
                self.op(Instruction::End);
            }
        }
    }

    /// スタックの上の i32 を作用 `k` の値の局所変数へ置く (値を使わなければ捨てる)。
    ///
    /// # 契約
    /// - 前: スタックの上に作用 `k` の値の i32 がある @caller
    /// - 後: 値 `Node::Load(k)` があればその局所変数へ置いて計算済みにし、無ければ捨てる命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(in crate::tier) fn yielded(&mut self, k: u32) {
        if let Some(at_node) = self.block.nodes.iter().position(|node| *node == Node::Load(EffectId(k))) {
            self.op(Instruction::LocalSet(FIRST_VALUE.saturating_add(u32::try_from(at_node).unwrap_or(u32::MAX))));
            if let Some(slot) = self.done.get_mut(at_node) {
                *slot = true;
            }
        } else {
            self.op(Instruction::Drop);
        }
    }

    /// 受け渡しの領域の `len` バイトを `addr` へ書く。失敗したら命令の前の状態 `before` で抜け、
    /// 実行中のブロックの命令を書き換えたら ([`Stored::Code`]) この命令の後の状態 `after` で抜ける
    /// (続きは書き換えた後のバイトから翻訳し直す)。
    ///
    /// # 契約
    /// - 後: 受け渡しの領域の `len` バイトを `addr` へ書く命令を足す。失敗したら `before` で、実行中のブロックの命令を書き換えたら `after` で抜ける
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Value, u32, Option<Step>, u32, Step) -> ())]
    fn block_transfer(&mut self, addr: Value, len: u32, before: Option<Step>, step: u32, after: Step) {
        self.transfer_with(addr, len, before, step, after, |_| {});
    }

    /// block_transfer と同じ。失敗の抜け道と書き換えの抜け道の間で `between` を呼ぶ (x87 の命令は、書き換えの抜け道が
    /// 命令の後の x87 の状態を書くように、ここで翻訳の途中の状態を命令の後にする)。
    ///
    /// # 契約
    /// - 後: block_transfer と同じ命令を足し、失敗の抜け道の後・書き換えの抜け道の前に between を呼ぶ
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Value, u32, Option<Step>, u32, Step, F) -> ())]
    pub(in crate::tier) fn transfer_with<F: FnOnce(&mut Self)>(&mut self, addr: Value, len: u32, before: Option<Step>, step: u32, after: Step, between: F) {
        self.op(Instruction::LocalGet(local(self.block, addr)));
        self.konst(len);
        self.op(Instruction::Call(Import::Store.index()));
        self.op(Instruction::LocalSet(self.status));
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Fault.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(before, step, Code::Fault);
        between(self);
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Code.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(Some(after), step.saturating_add(1), Code::Next);
    }
}

