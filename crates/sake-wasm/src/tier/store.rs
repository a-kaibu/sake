//! 命令の後の状態を記憶へ書く命令。

use wasm_encoder::Instruction;

use sake_ssa::ir::{Step, Value};

use super::entry::holds_entry;
use super::{REG_SLOTS, Tier, at_state, local, reach, state_uses};
use crate::abi;

impl Tier<'_> {
    /// 命令 `step` の後の状態を書くのに要る値 ([`state_uses`]) を計算して、記憶の状態の欄・EFLAGS (書き方は
    /// [`flags_write`])・EIP へ書く。
    ///
    /// # 契約
    /// - 後: 命令 `step` の後の状態を書くのに要る値を計算して、記憶のレジスタの欄 (入口の値のまま残る欄は書かない)、EFLAGS (store_flags)、EIP へ書く命令を足す
    /// - 変える: self
    pub(in crate::tier) fn store_state(&mut self, step: Step, chain: bool) {
        self.settle_state(step);
        for ((index, offset), value) in REG_SLOTS.into_iter().zip(step.after().regs) {
            self.store_slot(index, offset, value);
        }
        self.store_flags(&step);
        self.store_eip(step.after().eip, chain);
    }

    /// 入口のレジスタの局所変数を、記憶のレジスタの欄へ書く (入口の値のまま残る欄は書かない)。
    ///
    /// # 契約
    /// - 後: kept でない欄へ、入口の局所変数の値を書く命令を足す @test(registers_the_loop_keeps_are_not_written_back)
    /// - 変える: self.code
    pub(in crate::tier) fn store_entry_registers(&mut self) {
        for (index, offset) in REG_SLOTS {
            if !self.kept(index) {
                self.konst(0);
                self.op(Instruction::LocalGet(super::ENTRY.saturating_add(index)));
                self.op(Instruction::I32Store(at_state(offset)));
            }
        }
    }

    /// 命令 `step` の後の状態を書くのに要る値のうち、本筋で計算していないものを計算する。
    ///
    /// # 契約
    /// - 後: 命令 `step` の後の状態を書くのに要る値 (state_uses) を全て計算してある
    /// - 変える: self
    pub(in crate::tier) fn settle_state(&mut self, step: Step) {
        let mut need = core::mem::take(&mut self.need);
        need.clear();
        need.resize(self.block.nodes.len(), false);
        let top = reach(self.block, state_uses(self.block, &step).into_iter().flatten().map(|(value, _)| value), &mut need);
        for at in 0..=top {
            if crate::plan::pending(&need, &self.done, at) {
                self.compute(at);
            }
        }
        self.need = need;
    }

    /// 記憶の `offset` へ値 `value` を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してあるか式のまま書く値 @caller
    /// - 後: 記憶の `offset` へ値 `value` を書く命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Value) -> ())]
    pub(in crate::tier) fn store_word(&mut self, offset: u32, value: Value) {
        self.konst(0);
        self.value(value);
        self.op(Instruction::I32Store(at_state(offset)));
    }

    /// EIP の値 `eip` を記憶の EIP の欄へ書く。つなぎのある場合だけ局所変数にも残す。
    ///
    /// # 契約
    /// - 後: EIP の値 `eip` を記憶の EIP の欄へ書く命令を足す。chain ならつなぎの読む局所変数にも置く @test(compiled_exit_eip_and_steps_match_each_exit_kind)
    /// - 変える: self
    pub(in crate::tier) fn store_eip(&mut self, eip: Value, chain: bool) {
        if self.compact_exits && !chain {
            self.store_word(abi::EIP, eip);
            return;
        }
        let at = local(self.block, eip);
        let inline = self.inline.get(eip.index()).copied().unwrap_or(false);
        if inline && !self.compact_exits {
            self.expression(eip.index());
            self.op(Instruction::LocalSet(at));
        }
        self.konst(0);
        if inline && self.compact_exits {
            self.expression(eip.index());
            self.op(Instruction::LocalTee(at));
        } else {
            self.op(Instruction::LocalGet(at));
        }
        self.op(Instruction::I32Store(at_state(abi::EIP)));
    }

    /// 状態の欄 `index` (記憶の `offset`) へ値 `value` を書く。入口の値のまま残るなら書かない。
    ///
    /// # 契約
    /// - 後: 状態の欄 `index` (記憶の `offset`) へ値 `value` を書く命令を足す。入口の値のまま残るなら何も足さない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Value) -> ())]
    pub(in crate::tier) fn store_slot(&mut self, index: u32, offset: u32, value: Value) {
        if !(self.kept(index) && holds_entry(self.block, index, value)) {
            self.store_word(offset, value);
        }
    }
}
