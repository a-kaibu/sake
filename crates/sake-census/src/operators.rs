//! Wasm の命令の仲間分け: 整数の演算・浮動小数点の演算・v128 の SIMD。

use wasmparser::Operator;

/// v128 の SIMD の命令か (最適化の段が SSE のパックの計算に作る定数・欄の組み立てと取り出し・f32x4 と f64x2 の
/// 演算と比較・ビットの論理・全ての欄の真偽・整数の欄の単精度への変換)。記憶の読み書き (v128.load・store) は記憶の種類に数える。
///
/// # 契約
/// - 後: 上の v128 の命令のどれかか @test(the_census_sorts_each_operator_into_its_kind)
pub(super) const fn simd(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::V128Const { .. }
            | Operator::I32x4Splat
            | Operator::I32x4ReplaceLane { .. }
            | Operator::I64x2Splat
            | Operator::I64x2ReplaceLane { .. }
            | Operator::I64x2ExtractLane { .. }
            | Operator::F32x4Add
            | Operator::F32x4Sub
            | Operator::F32x4Mul
            | Operator::F32x4Div
            | Operator::F32x4Sqrt
            | Operator::F32x4PMin
            | Operator::F32x4PMax
            | Operator::F32x4Abs
            | Operator::F32x4Eq
            | Operator::F32x4Ne
            | Operator::F32x4Lt
            | Operator::F32x4Le
            | Operator::F32x4Gt
            | Operator::F32x4Ge
            | Operator::F64x2Add
            | Operator::F64x2Sub
            | Operator::F64x2Mul
            | Operator::F64x2Div
            | Operator::F64x2Sqrt
            | Operator::F64x2PMin
            | Operator::F64x2PMax
            | Operator::F64x2Abs
            | Operator::F64x2Eq
            | Operator::F64x2Ne
            | Operator::F64x2Lt
            | Operator::F64x2Le
            | Operator::F64x2Gt
            | Operator::F64x2Ge
            | Operator::V128And
            | Operator::V128Or
            | Operator::I32x4AllTrue
            | Operator::I64x2AllTrue
            | Operator::F32x4ConvertI32x4S
    ) || integer_simd(op)
}

/// 整数の欄の v128 の命令か (最適化の段が MMX の命令に作る、欄ごとの演算・比較・シフト・並べ替え・詰める・広げて掛ける・足し合わせる)。
///
/// # 契約
/// - 後: 上の v128 の命令のどれかか @test(mmx_blocks_use_only_counted_operators)
const fn integer_simd(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::I8x16Add
            | Operator::I16x8Add
            | Operator::I32x4Add
            | Operator::I64x2Add
            | Operator::I8x16Sub
            | Operator::I16x8Sub
            | Operator::I32x4Sub
            | Operator::I64x2Sub
            | Operator::I8x16AddSatS
            | Operator::I16x8AddSatS
            | Operator::I8x16AddSatU
            | Operator::I16x8AddSatU
            | Operator::I8x16SubSatS
            | Operator::I16x8SubSatS
            | Operator::I8x16SubSatU
            | Operator::I16x8SubSatU
            | Operator::I8x16Eq
            | Operator::I16x8Eq
            | Operator::I32x4Eq
            | Operator::I8x16GtS
            | Operator::I16x8GtS
            | Operator::I32x4GtS
            | Operator::I16x8Mul
            | Operator::I64x2Mul
            | Operator::I8x16AvgrU
            | Operator::I16x8AvgrU
            | Operator::I8x16MinU
            | Operator::I8x16MaxU
            | Operator::I16x8MinS
            | Operator::I16x8MaxS
            | Operator::I16x8Shl
            | Operator::I16x8ShrU
            | Operator::I16x8ShrS
            | Operator::I32x4Shl
            | Operator::I32x4ShrU
            | Operator::I32x4ShrS
            | Operator::I64x2Shl
            | Operator::I64x2ShrU
            | Operator::V128AndNot
            | Operator::V128Xor
            | Operator::I8x16Shuffle { .. }
            | Operator::I8x16NarrowI16x8S
            | Operator::I8x16NarrowI16x8U
            | Operator::I16x8NarrowI32x4S
            | Operator::I32x4ExtMulLowI16x8S
            | Operator::I32x4ExtMulLowI16x8U
            | Operator::I64x2ExtMulLowI32x4U
            | Operator::I32x4DotI16x8S
            | Operator::I16x8ExtAddPairwiseI8x16U
            | Operator::I32x4ExtAddPairwiseI16x8U
            | Operator::I8x16Bitmask
            | Operator::I32x4ExtractLane { .. }
            | Operator::I16x8ExtractLaneU { .. }
            | Operator::I16x8ReplaceLane { .. }
    )
}

/// 浮動小数点の命令か (最適化の段が SSE の計算に作る f32・f64 の定数・演算・比較と、整数との変換・読み替え)。
///
/// # 契約
/// - 後: f32・f64 の定数・四則・平方根・絶対値・比較・最も近い値と切り捨て・整数からの変換・整数への切り捨て・ビットの読み替えのどれかか @test(the_census_sorts_each_operator_into_its_kind)
pub(super) const fn float(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::F32Const { .. }
            | Operator::F64Const { .. }
            | Operator::F32Add
            | Operator::F32Sub
            | Operator::F32Mul
            | Operator::F32Div
            | Operator::F32Sqrt
            | Operator::F32Abs
            | Operator::F32Eq
            | Operator::F32Ne
            | Operator::F32Lt
            | Operator::F32Le
            | Operator::F32Gt
            | Operator::F32Ge
            | Operator::F32Nearest
            | Operator::F32Trunc
            | Operator::F64Add
            | Operator::F64Sub
            | Operator::F64Mul
            | Operator::F64Div
            | Operator::F64Sqrt
            | Operator::F64Abs
            | Operator::F64Eq
            | Operator::F64Ne
            | Operator::F64Lt
            | Operator::F64Le
            | Operator::F64Gt
            | Operator::F64Ge
            | Operator::F64Nearest
            | Operator::F64Trunc
            | Operator::F64Floor
            | Operator::F64Ceil
            | Operator::F64Neg
            | Operator::F32ConvertI32S
            | Operator::F64ConvertI32S
            | Operator::F64ConvertI64S
            | Operator::I64TruncF64S
            | Operator::F64PromoteF32
            | Operator::F32DemoteF64
            | Operator::I32TruncF32S
            | Operator::I32TruncF64S
            | Operator::F32ReinterpretI32
            | Operator::I32ReinterpretF32
            | Operator::F64ReinterpretI64
            | Operator::I64ReinterpretF64
    )
}

/// 演算の命令か (32・64 ビットの整数の演算・比較・変換、選択、捨てる)。
pub(super) const fn alu(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::I32Add
            | Operator::I32Sub
            | Operator::I32Mul
            | Operator::I32And
            | Operator::I32Or
            | Operator::I32Xor
            | Operator::I32Shl
            | Operator::I32ShrU
            | Operator::I32ShrS
            | Operator::I32Rotl
            | Operator::I32Rotr
            | Operator::I32Eq
            | Operator::I32Ne
            | Operator::I32Eqz
            | Operator::I32LtU
            | Operator::I32LtS
            | Operator::I32GtU
            | Operator::I32GtS
            | Operator::I32LeU
            | Operator::I32LeS
            | Operator::I32GeU
            | Operator::I32GeS
            | Operator::I32Clz
            | Operator::I32Ctz
            | Operator::I32Popcnt
            | Operator::I32DivU
            | Operator::I32DivS
            | Operator::I32RemU
            | Operator::I32RemS
            | Operator::I32Extend8S
            | Operator::I32Extend16S
            | Operator::I32WrapI64
            | Operator::I64Add
            | Operator::I64Sub
            | Operator::I64Mul
            | Operator::I64And
            | Operator::I64Or
            | Operator::I64Xor
            | Operator::I64Shl
            | Operator::I64ShrU
            | Operator::I64ShrS
            | Operator::I64Clz
            | Operator::I64Eq
            | Operator::I64Ne
            | Operator::I64Eqz
            | Operator::I64LtU
            | Operator::I64LtS
            | Operator::I64GeS
            | Operator::I64GtU
            | Operator::I64LeU
            | Operator::I64GeU
            | Operator::I64ExtendI32S
            | Operator::I64ExtendI32U
            | Operator::I64DivU
            | Operator::I64DivS
            | Operator::I64RemU
            | Operator::I64RemS
            | Operator::Select
            | Operator::Drop
    )
}
