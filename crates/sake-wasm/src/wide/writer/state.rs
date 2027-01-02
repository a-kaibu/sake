//! 状態の記憶とローカルの間の読み書き。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Kind, Step, Value};
use sake_ssa::isa::{Entry, LazyFlags, Statepoint};
use wasm_encoder::{BlockType, Instruction};
use crate::wide::places::{LAZY_OP, REGION, STATUS, TLB, lazy};
use crate::wide::{FLAGS, Target, abi, state_changes};
use crate::emit::at;
use super::{COMPUTE, Writer};

impl<M: Target> Writer<'_, M> {
    /// 入口の状態 `input` の欄へ、スタックの上の (番地 0, 値) の値を書く。
    ///
    /// # 契約
    /// - 後: 欄の種類の書き込みの命令を足す
    pub(super) fn store_slot(&mut self, input: M::Input) {
        let offset = abi::slot(M::slot(input));
        self.op(match input.kind() {
            Kind::Word => Instruction::I64Store(at(offset, 3)),
            Kind::Vector => Instruction::V128Store(at(offset, 4)),
        });
    }

    /// 入口の状態 `input` の局所変数を、その欄へ書く。
    ///
    /// # 契約
    /// - 後: 欄が局所変数の値になる命令を足す
    pub(in crate::wide) fn store_entry_local(&mut self, input: M::Input) {
        let local = self.entry_local(input);
        self.op(Instruction::I32Const(0));
        self.op(Instruction::LocalGet(local));
        self.store_slot(input);
    }

    /// 入口: 使う入口の状態を局所変数へ読む。
    ///
    /// # 契約
    /// - 後: `memory` (メモリを読み書きする) なら表と領域の先頭と、入口の状態 `entries` の局所変数を置く命令を足す
    #[flux_rs::spec(fn(&mut Self, bool, &[M::Input]) -> ())]
    pub(in crate::wide) fn begin(&mut self, memory: bool, entries: &[M::Input]) {
        if memory {
            for (local, offset) in [(TLB, abi::TLB_BASE), (REGION, abi::REGION_BASE)] {
                self.op(Instruction::I32Const(0));
                self.op(Instruction::I32Load(at(offset, 2)));
                self.op(Instruction::LocalSet(local));
            }
        }
        for input in entries {
            let offset = abi::slot(M::slot(*input));
            self.op(Instruction::I32Const(0));
            self.op(match input.kind() {
                Kind::Word => Instruction::I64Load(at(offset, 3)),
                Kind::Vector => Instruction::V128Load(at(offset, 4)),
            });
            let local = self.entry_local(*input);
            self.op(Instruction::LocalSet(local));
        }
    }

    /// 記憶のフラグが遅延していれば、入口のフラグの局所変数に値そのものを作り、領域の中なら [`LAZY_OP`] を 0 に、他は記憶を遅延して
    /// いない形にする。
    ///
    /// # 契約
    /// - 前: 入口のフラグの局所変数は記憶の欄の値 @caller
    /// - 後: 入口のフラグの局所変数が今のフラグの値になる命令を足す
    pub(in crate::wide) fn materialize_flags(&mut self) {
        let flags = self.entry_local(M::Input::FLAGS);
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Load(at(abi::LAZY_OP, 2)));
        self.op(Instruction::LocalTee(STATUS));
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(STATUS));
        self.op(Instruction::I32Const(FLAGS.cast_signed()));
        self.op(Instruction::I32Add);
        for offset in [abi::LAZY_A, abi::LAZY_B] {
            self.op(Instruction::I32Const(0));
            self.op(Instruction::I64Load(at(offset, 3)));
        }
        self.op(Instruction::LocalGet(flags));
        self.op(Instruction::Call(COMPUTE));
        self.op(Instruction::LocalSet(flags));
        if self.region.is_some() {
            self.op(Instruction::I32Const(0));
            self.op(Instruction::LocalSet(LAZY_OP));
        } else {
            self.store_entry_local(M::Input::FLAGS);
            self.store_lazy_op(0);
        }
        self.op(Instruction::End);
    }

    /// 領域の局所変数のフラグが遅延していれば、入口のフラグの局所変数に値そのものを作り、[`LAZY_OP`] を 0 にする。
    ///
    /// # 契約
    /// - 前: 入口のフラグ・遅延した形の局所変数は今の状態 @caller
    /// - 後: 入口のフラグの局所変数が今のフラグの値になる命令を足す @test(x64_runs_match_the_reference_at_every_budget)
    pub(in crate::wide) fn materialize_carried(&mut self) {
        let flags = self.entry_local(M::Input::FLAGS);
        self.op(Instruction::LocalGet(LAZY_OP));
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(LAZY_OP));
        self.op(Instruction::I32Const(FLAGS.cast_signed()));
        self.op(Instruction::I32Add);
        for local in lazy::<M>() {
            self.op(Instruction::LocalGet(local));
        }
        self.op(Instruction::LocalGet(flags));
        self.op(Instruction::Call(COMPUTE));
        self.op(Instruction::LocalSet(flags));
        self.op(Instruction::I32Const(0));
        self.op(Instruction::LocalSet(LAZY_OP));
        self.op(Instruction::End);
    }

    /// 遅延したフラグの演算の番号 `code` (0 なら遅延していない) を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 番号を記憶へ書く命令を足す
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn store_lazy_op(&mut self, code: u32) {
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Const(code.cast_signed()));
        self.op(Instruction::I32Store(at(abi::LAZY_OP, 2)));
    }

    /// 記憶の `offset` へ値 `value` を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してあるか式のまま書く値 @caller
    /// - 後: 記憶の `offset` へ値 `value` を書く命令を足す
    #[flux_rs::spec(fn(&mut Self, u32, Value) -> ())]
    pub(super) fn store_word(&mut self, offset: u32, value: Value) {
        self.op(Instruction::I32Const(0));
        self.value(value);
        self.op(Instruction::I64Store(at(offset, 3)));
    }

    /// 命令 `step` の後の状態を記憶へ書く。
    ///
    /// # 契約
    /// - 後: 要る値を計算し、入口から変わった欄・次の番地・フラグ (flags_write の形) を書く命令を足す
    pub(super) fn store_state(&mut self, step: &Step<M>, completed: u32) {
        self.settle(step, completed);
        let block = self.block;
        for &(input, value) in state_changes::row(block, self.changes, step, completed).iter() {
            self.op(Instruction::I32Const(0));
            self.value(value);
            self.store_slot(input);
        }
        self.store_word(abi::NEXT, step.after().next());
        let flags = abi::slot(M::slot(M::Input::FLAGS));
        match flags_write(block, step) {
            FlagsWrite::Unchanged => {}
            FlagsWrite::Lazy(lazy) => {
                if writes_prior(block, lazy) {
                    self.store_word(flags, lazy.prior);
                }
                self.store_lazy_op(lazy.op.code());
                self.store_word(abi::LAZY_A, lazy.a);
                self.store_word(abi::LAZY_B, lazy.b);
            }
            FlagsWrite::Value(value) => {
                self.store_word(flags, value);
                self.store_lazy_op(0);
            }
        }
    }
}
