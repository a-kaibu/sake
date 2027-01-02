//! 128 ビットの値の演算 ([`Packed`]) の Wasm の SIMD の命令。

use sake_isa::Sign;
use sake_ssa::ir::vector::{Half, Order, Packed};
use sake_ssa::ir::{Value, V128};
use wasm_encoder::Instruction;

use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Lane;

use super::Target;
use super::writer::Writer;

mod opcodes;
use self::opcodes::{bin, lowest, un};

impl<M: Target> Writer<'_, M> {
    /// 128 ビットの値を作るか使う演算 `op` の値をスタックに積む (使う値は計算してある)。
    ///
    /// # 契約
    /// - 前: `op` が使う値は計算してある @caller
    /// - 後: 演算の値 (一語なら i64、他は v128) を積む命令を足す @test(every_vector_operation_runs_the_same_in_wasm)
    pub(super) fn packed(&mut self, op: Packed) {
        use Instruction as I;
        match op {
            Packed::Const([low, high]) => self.op(I::V128Const((u128::from(low) | u128::from(high) << 64).cast_signed())),
            Packed::Join([low, high]) => {
                self.value(low);
                self.op(I::I64x2Splat);
                self.value(high);
                self.op(I::I64x2ReplaceLane(1));
            }
            Packed::Splat(width, value) => self.splat(width, value),
            Packed::Bin(op, values) => {
                self.vectors(values);
                self.op(bin(op));
            }
            Packed::Un(op, V128(a)) => {
                self.value(a);
                self.op(un(op));
            }
            // Wasm のシフトも、量を欄のビットの数で割った余りだけずらす。
            Packed::Fused(size, values) => {
                for V128(value) in values {
                    self.value(value);
                }
                self.op(match size {
                    Size::Single => I::F32x4RelaxedMadd,
                    Size::Double => I::F64x2RelaxedMadd,
                });
            }
            Packed::Shift(op, width, V128(a), by) => {
                self.value(a);
                self.value(by);
                self.op(I::I32WrapI64);
                self.op(crate::lanes::shift(op, width));
            }
            Packed::Pick(V128(mask), values) => {
                self.vectors(values);
                self.value(mask);
                self.op(I::V128Bitselect);
            }
            Packed::Shuffle(values, order) => {
                self.vectors(values);
                self.op(I::I8x16Shuffle(order.map(|at| at & 31)));
            }
            Packed::Half(V128(a), half) => {
                self.value(a);
                self.op(I::I64x2ExtractLane(match half {
                    Half::Low => 0,
                    Half::High => 1,
                }));
            }
            Packed::FromWord(sign, size, value) => {
                self.value(value);
                let (convert, splat) = match (sign, size) {
                    (Sign::Signed, Size::Single) => (I::F32ConvertI64S, I::F32x4Splat),
                    (Sign::Unsigned, Size::Single) => (I::F32ConvertI64U, I::F32x4Splat),
                    (Sign::Signed, Size::Double) => (I::F64ConvertI64S, I::F64x2Splat),
                    (Sign::Unsigned, Size::Double) => (I::F64ConvertI64U, I::F64x2Splat),
                };
                self.op(convert);
                self.op(splat);
            }
            Packed::ToWord(sign, size, V128(a)) => {
                self.value(a);
                self.op(lowest(size));
                self.op(match (sign, size) {
                    (Sign::Signed, Size::Single) => I::I64TruncSatF32S,
                    (Sign::Unsigned, Size::Single) => I::I64TruncSatF32U,
                    (Sign::Signed, Size::Double) => I::I64TruncSatF64S,
                    (Sign::Unsigned, Size::Double) => I::I64TruncSatF64U,
                });
            }
            Packed::Test(order, size, [V128(a), V128(b)]) => {
                for value in [a, b] {
                    self.value(value);
                    self.op(lowest(size));
                }
                self.op(match (order, size) {
                    (Order::Equal, Size::Single) => I::F32Eq,
                    (Order::Equal, Size::Double) => I::F64Eq,
                    (Order::NotEqual, Size::Single) => I::F32Ne,
                    (Order::NotEqual, Size::Double) => I::F64Ne,
                    (Order::Less, Size::Single) => I::F32Lt,
                    (Order::Less, Size::Double) => I::F64Lt,
                    (Order::LessEqual, Size::Single) => I::F32Le,
                    (Order::LessEqual, Size::Double) => I::F64Le,
                });
                self.op(I::I64ExtendI32U);
            }
            Packed::Mask(width, V128(a)) => {
                self.value(a);
                self.op(match width {
                    Lane::B => I::I8x16Bitmask,
                    Lane::W => I::I16x8Bitmask,
                    Lane::D => I::I32x4Bitmask,
                    Lane::Q => I::I64x2Bitmask,
                });
                self.op(I::I64ExtendI32U);
            }
        }
    }

    /// 二つの 128 ビットの値を順に積む。
    #[flux_rs::spec(fn(&mut Self, [V128; 2]) -> ())]
    fn vectors(&mut self, [V128(a), V128(b)]: [V128; 2]) {
        self.value(a);
        self.value(b);
    }

    /// 一語 `value` の下位の欄を全ての欄に並べた値を積む。
    ///
    /// # 契約
    /// - 前: 値は計算してある @caller
    /// - 後: v128 を積む命令を足す @test(every_vector_operation_runs_the_same_in_wasm)
    fn splat(&mut self, width: Lane, value: Value) {
        self.value(value);
        if width != Lane::Q {
            self.op(Instruction::I32WrapI64);
        }
        self.op(match width {
            Lane::B => Instruction::I8x16Splat,
            Lane::W => Instruction::I16x8Splat,
            Lane::D => Instruction::I32x4Splat,
            Lane::Q => Instruction::I64x2Splat,
        });
    }
}
