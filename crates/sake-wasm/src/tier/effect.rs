//! 最適化の段の作用: 読み出し・書き込み (速い経路と import) と、CPU の例外 (#DE)。

use sake_ssa::ir::{Effect, Node, Step, Value};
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
    pub(super) fn effect(&mut self, k: u32, effect: Effect, before: Option<Step>, step: u32, after: Step) {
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
                if let Some(at_node) = self.block.nodes.iter().position(|node| *node == Node::Load(k)) {
                    self.op(Instruction::LocalSet(FIRST_VALUE.saturating_add(u32::try_from(at_node).unwrap_or(u32::MAX))));
                    if let Some(slot) = self.done.get_mut(at_node) {
                        *slot = true;
                    }
                } else {
                    self.op(Instruction::Drop);
                }
            }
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

    /// 受け渡しの領域の `len` バイトを `addr` へ書く。失敗したら命令の前の状態 `before` で抜け、
    /// 実行中のブロックの命令を書き換えたら ([`Stored::Code`]) この命令の後の状態 `after` で抜ける
    /// (続きは書き換えた後のバイトから翻訳し直す)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受け渡しの領域の `len` バイトを `addr` へ書く命令を足す。失敗したら `before` で、実行中のブロックの命令を書き換えたら `after` で抜ける
    /// - 変える: self
    fn block_transfer(&mut self, addr: Value, len: u32, before: Option<Step>, step: u32, after: Step) {
        self.op(Instruction::LocalGet(local(self.block, addr)));
        self.konst(len);
        self.op(Instruction::Call(Import::Store.index()));
        self.op(Instruction::LocalSet(self.status));
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Fault.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(before, step, Code::Fault);
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Code.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(Some(after), step.saturating_add(1), Code::Next);
    }
}
