//! ゲストのメモリの読み書き。

use sake_ssa::ir::{Step, V128, Value};
use wasm_encoder::{BlockType, Instruction};
use crate::wide::places::STATUS;
use crate::wide::{Data, MemoryPath, Target, abi, fast};
use crate::abi::{Code, Stored};
use crate::emit::at;
use super::{LOAD, STORE, Writer};

impl<M: Target> Writer<'_, M> {
    /// import へ渡す番地。
    ///
    /// # 契約
    /// - 前: `addr` は番地の i64 の局所変数 @caller
    /// - 後: `addr` の値を積む命令。札を使わない CPU では、上の 8 ビットをビット 55 と同じにした値 (利用者の番地なら札を除いたもの。ビット 55 が 1 の番地は、どちらでも利用者の番地でない) @test(tagged_arm64_addresses_stay_in_the_block)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn bus_address(&mut self, addr: u32) {
        self.op(Instruction::LocalGet(addr));
        if M::TAGS {
            for shift in [Instruction::I64Shl, Instruction::I64ShrS] {
                self.op(Instruction::I64Const(8));
                self.op(shift);
            }
        }
    }

    /// 作用 `k` の読み出し。命令の前の状態は `before` (無ければブロックの入口)、その命令は `index` 番目。
    ///
    /// # 契約
    /// - 前: `addr` の値は計算してある @caller
    /// - 後: 速い経路で、外れたら import で読んで値の局所変数へ置く (使わない値は捨てる) 命令を足す。完了しなければ命令の前の状態で Interpret
    #[flux_rs::spec(fn(&mut Self, usize, fast::Read, Value, Option<&Step<M>>, u32) -> ())]
    pub(super) fn read(&mut self, k: usize, read: fast::Read, addr: Value, before: Option<&Step<M>>, index: u32) {
        let addr = self.local(addr);
        let access = fast::Access::Load(read);
        if self.path == MemoryPath::Guarded {
            fast::open(&mut self.code, access, addr);
        }
        self.bus_address(addr);
        self.op(Instruction::I32Const(access.bytes().cast_signed()));
        self.op(Instruction::Call(LOAD));
        self.leave_if(before, index);
        self.op(Instruction::I32Const(0));
        self.op(fast::load(read, at(abi::SCRATCH, 0)));
        if self.path == MemoryPath::Guarded {
            self.op(Instruction::End);
        }
        self.op(match self.loaded.get(k).copied().flatten().and_then(Value::at).and_then(|value| self.places.value(value)) {
            Some(local) => Instruction::LocalSet(local),
            None => Instruction::Drop,
        });
    }

    /// 命令 `step` の書き込み。命令の前の状態は `before` (無ければブロックの入口)、その命令は `index` 番目。
    ///
    /// # 契約
    /// - 前: `addr` と `data` の値は計算してある @caller
    /// - 後: 速い経路で、外れたら import で書く命令を足す。完了しなければ命令の前の状態で Interpret、命令のバイトを書き換えたら命令の後の状態で Next
    #[flux_rs::spec(fn(&mut Self, Value, Data, Option<&Step<M>>, u32, &Step<M>) -> ())]
    pub(super) fn write(&mut self, addr: Value, data: Data, before: Option<&Step<M>>, index: u32, step: &Step<M>) {
        let addr = self.local(addr);
        let access = match data {
            Data::One(size, value) => fast::Access::Store(size, self.local(value)),
            Data::Two([low, high]) => fast::Access::StorePair([self.local(low), self.local(high)]),
            Data::Vector(V128(value)) => fast::Access::StoreVector(self.local(value)),
            Data::Pair([V128(low), V128(high)]) => fast::Access::StoreVectors([self.local(low), self.local(high)]),
            Data::Zeros => fast::Access::StoreZeros,
        };
        if self.path == MemoryPath::Guarded {
            fast::open(&mut self.code, access, addr);
        }
        let mut stage = |value: u32, instruction: Instruction<'static>| {
            self.op(Instruction::I32Const(0));
            self.op(Instruction::LocalGet(value));
            self.op(instruction);
        };
        match access {
            fast::Access::Store(size, value) => stage(value, fast::store(size, at(abi::SCRATCH, 0))),
            fast::Access::StorePair([low, high]) => {
                stage(low, Instruction::I64Store(at(abi::SCRATCH, 3)));
                stage(high, Instruction::I64Store(at(abi::SCRATCH.saturating_add(8), 3)));
            }
            fast::Access::StoreVector(value) => stage(value, Instruction::V128Store(at(abi::SCRATCH, 4))),
            fast::Access::StoreVectors([low, high]) => {
                stage(low, Instruction::V128Store(at(abi::SCRATCH, 4)));
                stage(high, Instruction::V128Store(at(abi::SCRATCH.saturating_add(16), 4)));
            }
            fast::Access::StoreZeros => {
                // 受け渡しの領域は 32 バイトなので、遅い経路は 0 を二回に分けて書く。塊は頁を跨がないので、二回目が失敗することはなく、
                // 失敗しても命令は 0 を書くだけなので、参照実行器がやり直して同じ結果になる。
                for offset in [0, 16] {
                    self.op(Instruction::I32Const(0));
                    self.op(Instruction::V128Const(0));
                    self.op(Instruction::V128Store(at(abi::SCRATCH.saturating_add(offset), 4)));
                }
            }
            fast::Access::Load(_) => {}
        }
        self.bus_address(addr);
        if access == fast::Access::StoreZeros {
            self.op(Instruction::I32Const(abi::SCRATCH_BYTES.cast_signed()));
            self.op(Instruction::Call(STORE));
            self.op(Instruction::LocalSet(STATUS));
            self.bus_address(addr);
            self.op(Instruction::I64Const(i64::from(abi::SCRATCH_BYTES)));
            self.op(Instruction::I64Add);
            self.op(Instruction::I32Const(abi::SCRATCH_BYTES.cast_signed()));
            self.op(Instruction::Call(STORE));
            self.op(Instruction::LocalGet(STATUS));
            self.op(Instruction::I32Or);
        } else {
            self.op(Instruction::I32Const(access.bytes().cast_signed()));
            self.op(Instruction::Call(STORE));
        }
        // 結果の番号はビットの和にできる (失敗が 1、命令のバイトの書き換えが 2)。
        self.op(Instruction::LocalTee(STATUS));
        self.op(Instruction::I32Const(Stored::Fault.number()));
        self.op(Instruction::I32And);
        self.leave_if(before, index);
        self.op(Instruction::LocalGet(STATUS));
        self.op(Instruction::I32Const(Stored::Code.number()));
        self.op(Instruction::I32And);
        self.op(Instruction::If(BlockType::Empty));
        self.exit(Some(step), index.saturating_add(1), Code::Next);
        self.op(Instruction::End);
        if self.path == MemoryPath::Guarded {
            self.op(Instruction::End);
        }
    }

    /// スタックの上の i32 が 0 でなければ、命令の前の状態で抜ける。
    ///
    /// # 契約
    /// - 後: スタックの上の i32 が 0 でなければ `before` の状態 (無ければブロックの入口) と命令の数 `steps` で Interpret を返す命令を足す
    #[flux_rs::spec(fn(&mut Self, Option<&Step<M>>, u32) -> ())]
    pub(super) fn leave_if(&mut self, before: Option<&Step<M>>, steps: u32) {
        self.op(Instruction::If(BlockType::Empty));
        self.exit(before, steps, Code::Interpret);
        self.op(Instruction::End);
    }
}
