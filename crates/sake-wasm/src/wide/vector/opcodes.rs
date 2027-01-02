//! ベクトルの演算に当たる Wasm の命令。

use sake_isa::Sign;
use sake_ssa::ir::vector::{Change, FloatBin, FloatUn, Half, Middle, Order, Short, Tiny, Toward, VectorBin, VectorUn};
use wasm_encoder::Instruction;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Lane;

/// 二項演算の命令。引数は `a`、`b` の順に積む。
///
/// # 契約
/// - 後: [`VectorBin::apply`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
pub(super) const fn bin(op: VectorBin) -> Instruction<'static> {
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
        VectorBin::Float(op, size) => float_bin(op, size),
    }
}

/// 半分の欄どうしの、倍の幅の積の命令。
///
/// # 契約
/// - 後: [`VectorBin::MulLong`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
pub(super) const fn mul_long(sign: Sign, half: Half, width: Short) -> Instruction<'static> {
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

/// 浮動小数点の欄ごとの二項演算の命令。
///
/// # 契約
/// - 後: [`VectorBin::Float`] と同じ値を積む命令 (計算の結果の NaN のビットは実行器が決める) @test(every_vector_operation_runs_the_same_in_wasm)
pub(super) const fn float_bin(op: FloatBin, size: Size) -> Instruction<'static> {
    use Instruction as I;
    match (op, size) {
        (FloatBin::Add, Size::Single) => I::F32x4Add,
        (FloatBin::Add, Size::Double) => I::F64x2Add,
        (FloatBin::Sub, Size::Single) => I::F32x4Sub,
        (FloatBin::Sub, Size::Double) => I::F64x2Sub,
        (FloatBin::Mul, Size::Single) => I::F32x4Mul,
        (FloatBin::Mul, Size::Double) => I::F64x2Mul,
        (FloatBin::Div, Size::Single) => I::F32x4Div,
        (FloatBin::Div, Size::Double) => I::F64x2Div,
        (FloatBin::Least, Size::Single) => I::F32x4PMin,
        (FloatBin::Least, Size::Double) => I::F64x2PMin,
        (FloatBin::Most, Size::Single) => I::F32x4PMax,
        (FloatBin::Most, Size::Double) => I::F64x2PMax,
        (FloatBin::Compare(Order::Equal), Size::Single) => I::F32x4Eq,
        (FloatBin::Compare(Order::Equal), Size::Double) => I::F64x2Eq,
        (FloatBin::Compare(Order::NotEqual), Size::Single) => I::F32x4Ne,
        (FloatBin::Compare(Order::NotEqual), Size::Double) => I::F64x2Ne,
        (FloatBin::Compare(Order::Less), Size::Single) => I::F32x4Lt,
        (FloatBin::Compare(Order::Less), Size::Double) => I::F64x2Lt,
        (FloatBin::Compare(Order::LessEqual), Size::Single) => I::F32x4Le,
        (FloatBin::Compare(Order::LessEqual), Size::Double) => I::F64x2Le,
    }
}

/// 浮動小数点の欄ごとの単項演算の命令。
///
/// # 契約
/// - 後: [`VectorUn::Float`] と同じ値を積む命令 (計算の結果の NaN のビットは実行器が決める) @test(every_vector_operation_runs_the_same_in_wasm)
pub(super) const fn float_un(op: FloatUn, size: Size) -> Instruction<'static> {
    use Instruction as I;
    match (op, size) {
        (FloatUn::Abs, Size::Single) => I::F32x4Abs,
        (FloatUn::Abs, Size::Double) => I::F64x2Abs,
        (FloatUn::Neg, Size::Single) => I::F32x4Neg,
        (FloatUn::Neg, Size::Double) => I::F64x2Neg,
        (FloatUn::Sqrt, Size::Single) => I::F32x4Sqrt,
        (FloatUn::Sqrt, Size::Double) => I::F64x2Sqrt,
        (FloatUn::Round(Toward::Nearest), Size::Single) => I::F32x4Nearest,
        (FloatUn::Round(Toward::Nearest), Size::Double) => I::F64x2Nearest,
        (FloatUn::Round(Toward::Zero), Size::Single) => I::F32x4Trunc,
        (FloatUn::Round(Toward::Zero), Size::Double) => I::F64x2Trunc,
        (FloatUn::Round(Toward::Down), Size::Single) => I::F32x4Floor,
        (FloatUn::Round(Toward::Down), Size::Double) => I::F64x2Floor,
        (FloatUn::Round(Toward::Up), Size::Single) => I::F32x4Ceil,
        (FloatUn::Round(Toward::Up), Size::Double) => I::F64x2Ceil,
    }
}

/// 欄の種類の変換の命令。
///
/// # 契約
/// - 後: [`VectorUn::Change`] と同じ値を積む命令 (計算の結果の NaN のビットは実行器が決める) @test(every_vector_operation_runs_the_same_in_wasm)
pub(super) const fn change(op: Change) -> Instruction<'static> {
    use Instruction as I;
    match op {
        Change::Promote => I::F64x2PromoteLowF32x4,
        Change::Demote => I::F32x4DemoteF64x2Zero,
        Change::FromInts(Sign::Signed, Size::Single) => I::F32x4ConvertI32x4S,
        Change::FromInts(Sign::Unsigned, Size::Single) => I::F32x4ConvertI32x4U,
        Change::FromInts(Sign::Signed, Size::Double) => I::F64x2ConvertLowI32x4S,
        Change::FromInts(Sign::Unsigned, Size::Double) => I::F64x2ConvertLowI32x4U,
        Change::ToInts(Sign::Signed, Size::Single) => I::I32x4TruncSatF32x4S,
        Change::ToInts(Sign::Unsigned, Size::Single) => I::I32x4TruncSatF32x4U,
        Change::ToInts(Sign::Signed, Size::Double) => I::I32x4TruncSatF64x2SZero,
        Change::ToInts(Sign::Unsigned, Size::Double) => I::I32x4TruncSatF64x2UZero,
    }
}

/// 最下位の浮動小数点の欄を取り出す命令。
pub(super) const fn lowest(size: Size) -> Instruction<'static> {
    match size {
        Size::Single => Instruction::F32x4ExtractLane(0),
        Size::Double => Instruction::F64x2ExtractLane(0),
    }
}

/// 単項演算の命令。
///
/// # 契約
/// - 後: [`VectorUn::apply`] と同じ値を積む命令 @test(every_vector_operation_runs_the_same_in_wasm)
pub(super) const fn un(op: VectorUn) -> Instruction<'static> {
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
        VectorUn::Float(op, size) => float_un(op, size),
        VectorUn::Change(op) => change(op),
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
pub(super) const fn extend(sign: Sign, half: Half, width: Short) -> Instruction<'static> {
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
