//! オペランドのビットと、結果の置き方。

use sake_cpu::ieee::Size;
use sake_ssa::ir::Value;
use wasm_encoder::Instruction;
use crate::tier::Tier;
use crate::tier::effect::guard::{Operands, Relation};
use crate::tier::xmm::{HIGH_LANE, ScalarFact, half};

impl Tier<'_> {
    /// CMPSS・CMPSD: XMM `dst` の最下位の欄を、NaN でない二つのオペランドの間で述語の形 `relation` が成り立てば全て 1、で
    /// なければ全て 0 にする。
    ///
    /// # 契約
    /// - 前: 局所変数 `operands` の a・b は計算してあり、番人を通った @caller
    /// - 後: 欄のマスクを XMM の下位の半分へ置く命令を足す @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(comparisons_and_shifts_by_a_register_stay_in_the_module)
    #[flux_rs::spec(fn(&mut Self, Size, Relation, Operands, sake_cpu::RegBits) -> ())]
    pub(super) fn mask_low(&mut self, size: Size, relation: Relation, operands: Operands, dst: sake_cpu::RegBits) {
        let (ones, zero) = match size {
            Size::Single => (Instruction::I32Const(-1), Instruction::I32Const(0)),
            Size::Double => (Instruction::I64Const(-1), Instruction::I64Const(0)),
        };
        match relation {
            Relation::Always(true) => self.op(ones),
            Relation::Always(false) => self.op(zero),
            Relation::Test(compare) => {
                self.op(ones);
                self.op(zero);
                self.op(Instruction::LocalGet(operands.a));
                self.op(Instruction::LocalGet(operands.b));
                self.op(compare);
                self.op(Instruction::Select);
            }
        }
        self.set_low(size, None, half(dst, 0));
    }

    /// 半分 `source` の下位の値のビットを積む: 単精度は下位の欄の i32、倍精度は半分の i64。
    #[flux_rs::spec(fn(&mut Self, Size, usize) -> ())]
    pub(in crate::tier::effect) fn half_bits(&mut self, size: Size, source: usize) {
        self.op(Instruction::LocalGet(self.half_local(source)));
        if size == Size::Single {
            self.op(Instruction::I32WrapI64);
        }
    }

    /// スタックの上の値のビット (単精度は i32、倍精度は i64) を半分 `dst` の下位の値にする (単精度は上位の欄を残す)。
    #[flux_rs::spec(fn(&mut Self, Size, Option<ScalarFact>, usize) -> ())]
    pub(super) fn set_low(&mut self, size: Size, fact: Option<ScalarFact>, dst: usize) {
        let local = self.half_local(dst);
        if size == Size::Single {
            self.op(Instruction::I64ExtendI32U);
            self.op(Instruction::LocalGet(local));
            self.op(Instruction::I64Const(HIGH_LANE.cast_signed()));
            self.op(Instruction::I64And);
            self.op(Instruction::I64Or);
        }
        self.op(Instruction::LocalSet(local));
        self.wrote_half(dst, fact);
    }

    /// オペランドのビット (`low`・`high` の値) を積む: 単精度は `low` の i32、倍精度は (`high` << 32) | `low` の i64。
    pub(in crate::tier::effect) fn operand_bits(&mut self, size: Size, low: Value, high: Value) {
        match size {
            Size::Single => self.value(low),
            Size::Double => {
                self.value(high);
                self.op(Instruction::I64ExtendI32U);
                self.op(Instruction::I64Const(32));
                self.op(Instruction::I64Shl);
                self.value(low);
                self.op(Instruction::I64ExtendI32U);
                self.op(Instruction::I64Or);
            }
        }
    }
}
