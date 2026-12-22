//! 128 ビットの値の演算 ([`Packed`]) の Wasm の SIMD の命令。

use sake_ssa::ir::vector::{Half, Middle, Packed, Short, Sign, Tiny, VectorBin, VectorUn};
use sake_ssa::ir::{Value, V128};
use wasm_encoder::Instruction;

use sake_cpu::inst::sse::Lane;

use super::Target;
use super::writer::Writer;

/// 二項演算の命令。引数は `a`、`b` の順に積む。
///
/// # 契約
/// - 後: [`VectorBin::apply`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
const fn bin(op: VectorBin) -> Instruction<'static> {
    use Instruction as I;
    match op {
        VectorBin::And => I::V128And,
        VectorBin::AndNot => I::V128AndNot,
        VectorBin::Or => I::V128Or,
        VectorBin::Xor => I::V128Xor,
        VectorBin::Add(Lane::B) => I::I8x16Add,
        VectorBin::Add(Lane::W) => I::I16x8Add,
        VectorBin::Add(Lane::D) => I::I32x4Add,
        VectorBin::Add(Lane::Q) => I::I64x2Add,
        VectorBin::Sub(Lane::B) => I::I8x16Sub,
        VectorBin::Sub(Lane::W) => I::I16x8Sub,
        VectorBin::Sub(Lane::D) => I::I32x4Sub,
        VectorBin::Sub(Lane::Q) => I::I64x2Sub,
        VectorBin::MulWord => I::I16x8Mul,
        VectorBin::MulDword => I::I32x4Mul,
        VectorBin::MulQword => I::I64x2Mul,
        VectorBin::Equal(Lane::B) => I::I8x16Eq,
        VectorBin::Equal(Lane::W) => I::I16x8Eq,
        VectorBin::Equal(Lane::D) => I::I32x4Eq,
        VectorBin::Equal(Lane::Q) => I::I64x2Eq,
        VectorBin::Greater(Lane::B) => I::I8x16GtS,
        VectorBin::Greater(Lane::W) => I::I16x8GtS,
        VectorBin::Greater(Lane::D) => I::I32x4GtS,
        VectorBin::Greater(Lane::Q) => I::I64x2GtS,
        VectorBin::GreaterUnsigned(Short::B) => I::I8x16GtU,
        VectorBin::GreaterUnsigned(Short::W) => I::I16x8GtU,
        VectorBin::GreaterUnsigned(Short::D) => I::I32x4GtU,
        VectorBin::Min(Sign::Signed, Short::B) => I::I8x16MinS,
        VectorBin::Min(Sign::Signed, Short::W) => I::I16x8MinS,
        VectorBin::Min(Sign::Signed, Short::D) => I::I32x4MinS,
        VectorBin::Min(Sign::Unsigned, Short::B) => I::I8x16MinU,
        VectorBin::Min(Sign::Unsigned, Short::W) => I::I16x8MinU,
        VectorBin::Min(Sign::Unsigned, Short::D) => I::I32x4MinU,
        VectorBin::Max(Sign::Signed, Short::B) => I::I8x16MaxS,
        VectorBin::Max(Sign::Signed, Short::W) => I::I16x8MaxS,
        VectorBin::Max(Sign::Signed, Short::D) => I::I32x4MaxS,
        VectorBin::Max(Sign::Unsigned, Short::B) => I::I8x16MaxU,
        VectorBin::Max(Sign::Unsigned, Short::W) => I::I16x8MaxU,
        VectorBin::Max(Sign::Unsigned, Short::D) => I::I32x4MaxU,
        VectorBin::AddClamped(Sign::Signed, Tiny::B) => I::I8x16AddSatS,
        VectorBin::AddClamped(Sign::Signed, Tiny::W) => I::I16x8AddSatS,
        VectorBin::AddClamped(Sign::Unsigned, Tiny::B) => I::I8x16AddSatU,
        VectorBin::AddClamped(Sign::Unsigned, Tiny::W) => I::I16x8AddSatU,
        VectorBin::SubClamped(Sign::Signed, Tiny::B) => I::I8x16SubSatS,
        VectorBin::SubClamped(Sign::Signed, Tiny::W) => I::I16x8SubSatS,
        VectorBin::SubClamped(Sign::Unsigned, Tiny::B) => I::I8x16SubSatU,
        VectorBin::SubClamped(Sign::Unsigned, Tiny::W) => I::I16x8SubSatU,
        VectorBin::Average(Tiny::B) => I::I8x16AvgrU,
        VectorBin::Average(Tiny::W) => I::I16x8AvgrU,
        VectorBin::MulLong(sign, half, width) => mul_long(sign, half, width),
        VectorBin::Narrow(Sign::Signed, Middle::W) => I::I8x16NarrowI16x8S,
        VectorBin::Narrow(Sign::Signed, Middle::D) => I::I16x8NarrowI32x4S,
        VectorBin::Narrow(Sign::Unsigned, Middle::W) => I::I8x16NarrowI16x8U,
        VectorBin::Narrow(Sign::Unsigned, Middle::D) => I::I16x8NarrowI32x4U,
        VectorBin::MulAdd => I::I32x4DotI16x8S,
        VectorBin::Swizzle => I::I8x16Swizzle,
    }
}

/// 半分の欄どうしの、倍の幅の積の命令。
///
/// # 契約
/// - 後: [`VectorBin::MulLong`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
const fn mul_long(sign: Sign, half: Half, width: Short) -> Instruction<'static> {
    use Instruction as I;
    match (width, half, sign) {
        (Short::B, Half::Low, Sign::Signed) => I::I16x8ExtMulLowI8x16S,
        (Short::B, Half::Low, Sign::Unsigned) => I::I16x8ExtMulLowI8x16U,
        (Short::B, Half::High, Sign::Signed) => I::I16x8ExtMulHighI8x16S,
        (Short::B, Half::High, Sign::Unsigned) => I::I16x8ExtMulHighI8x16U,
        (Short::W, Half::Low, Sign::Signed) => I::I32x4ExtMulLowI16x8S,
        (Short::W, Half::Low, Sign::Unsigned) => I::I32x4ExtMulLowI16x8U,
        (Short::W, Half::High, Sign::Signed) => I::I32x4ExtMulHighI16x8S,
        (Short::W, Half::High, Sign::Unsigned) => I::I32x4ExtMulHighI16x8U,
        (Short::D, Half::Low, Sign::Signed) => I::I64x2ExtMulLowI32x4S,
        (Short::D, Half::Low, Sign::Unsigned) => I::I64x2ExtMulLowI32x4U,
        (Short::D, Half::High, Sign::Signed) => I::I64x2ExtMulHighI32x4S,
        (Short::D, Half::High, Sign::Unsigned) => I::I64x2ExtMulHighI32x4U,
    }
}

/// 単項演算の命令。
///
/// # 契約
/// - 後: [`VectorUn::apply`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
const fn un(op: VectorUn) -> Instruction<'static> {
    use Instruction as I;
    match op {
        VectorUn::Not => I::V128Not,
        VectorUn::Abs(Lane::B) => I::I8x16Abs,
        VectorUn::Abs(Lane::W) => I::I16x8Abs,
        VectorUn::Abs(Lane::D) => I::I32x4Abs,
        VectorUn::Abs(Lane::Q) => I::I64x2Abs,
        VectorUn::Neg(Lane::B) => I::I8x16Neg,
        VectorUn::Neg(Lane::W) => I::I16x8Neg,
        VectorUn::Neg(Lane::D) => I::I32x4Neg,
        VectorUn::Neg(Lane::Q) => I::I64x2Neg,
        VectorUn::CountOnes => I::I8x16Popcnt,
        VectorUn::Extend(sign, half, width) => extend(sign, half, width),
        VectorUn::AddPairs(Sign::Signed, Tiny::B) => I::I16x8ExtAddPairwiseI8x16S,
        VectorUn::AddPairs(Sign::Unsigned, Tiny::B) => I::I16x8ExtAddPairwiseI8x16U,
        VectorUn::AddPairs(Sign::Signed, Tiny::W) => I::I32x4ExtAddPairwiseI16x8S,
        VectorUn::AddPairs(Sign::Unsigned, Tiny::W) => I::I32x4ExtAddPairwiseI16x8U,
    }
}

/// 半分の欄を倍の幅へ広げる命令。
///
/// # 契約
/// - 後: [`VectorUn::Extend`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
const fn extend(sign: Sign, half: Half, width: Short) -> Instruction<'static> {
    use Instruction as I;
    match (width, half, sign) {
        (Short::B, Half::Low, Sign::Signed) => I::I16x8ExtendLowI8x16S,
        (Short::B, Half::Low, Sign::Unsigned) => I::I16x8ExtendLowI8x16U,
        (Short::B, Half::High, Sign::Signed) => I::I16x8ExtendHighI8x16S,
        (Short::B, Half::High, Sign::Unsigned) => I::I16x8ExtendHighI8x16U,
        (Short::W, Half::Low, Sign::Signed) => I::I32x4ExtendLowI16x8S,
        (Short::W, Half::Low, Sign::Unsigned) => I::I32x4ExtendLowI16x8U,
        (Short::W, Half::High, Sign::Signed) => I::I32x4ExtendHighI16x8S,
        (Short::W, Half::High, Sign::Unsigned) => I::I32x4ExtendHighI16x8U,
        (Short::D, Half::Low, Sign::Signed) => I::I64x2ExtendLowI32x4S,
        (Short::D, Half::Low, Sign::Unsigned) => I::I64x2ExtendLowI32x4U,
        (Short::D, Half::High, Sign::Signed) => I::I64x2ExtendHighI32x4S,
        (Short::D, Half::High, Sign::Unsigned) => I::I64x2ExtendHighI32x4U,
    }
}

impl<M: Target> Writer<'_, M> {
    /// 128 ビットの値を作るか使う演算 `op` の値をスタックに積む (使う値は計算してある)。
    ///
    /// # 契約
    /// - 前: `op` が使う値は計算してある @caller
    /// - 後: 演算の値 (一語なら i64、他は v128) を積む命令を足す @test(every_vector_operation_runs_the_same_in_wasm)
    /// - 変える: self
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
    ///
    /// # 契約
    /// - 前: 値は計算してある @caller
    /// - 後: v128 を二つ積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも (命令を書くだけ)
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
    /// - 変える: self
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
