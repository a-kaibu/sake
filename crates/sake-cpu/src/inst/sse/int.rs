//! 整数の演算、並べ替え、移動の形。

use sake_isa::Fraction;
use super::Sse3;
use crate::ieee::Size;
use crate::state::RegBits;
use super::{Float, Lanes, Sse, Xmm};

/// ビットの演算 (ANDPS・ANDPD・PAND など、128 ビット全て)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bits {
    /// 論理積。
    And,
    /// 一つ目の否定との論理積 (`!dst & src`)。
    AndNot,
    /// 論理和。
    Or,
    /// 排他的論理和。
    Xor,
}

/// 欄の並びの浮動小数点と整数の変換 (最下位の欄だけの変換は [`Sse::Resize`]・[`Sse::ConvertFromInt`]・[`Sse::ConvertToInt`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convert {
    /// CVTPS2PD (下位 2 つの単精度から倍精度 2 つ) と CVTPD2PS (倍精度 2 つを下位 2 つの単精度へ、上は 0)。
    Packed(Size),
    /// CVTDQ2PS: 整数 4 つから単精度 4 つ。
    IntsToSingles,
    /// CVTPS2DQ・CVTTPS2DQ: 単精度 4 つから整数 4 つ (小数部を捨てるか丸めるか)。
    SinglesToInts(Fraction),
    /// CVTDQ2PD: 下位の整数 2 つから倍精度 2 つ。
    IntsToDoubles,
    /// CVTPD2DQ・CVTTPD2DQ: 倍精度 2 つから下位の整数 2 つ (上は 0、小数部を捨てるか丸めるか)。
    DoublesToInts(Fraction),
}

/// 整数の欄の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// 8 ビット。
    B,
    /// 16 ビット。
    W,
    /// 32 ビット。
    D,
    /// 64 ビット。
    Q,
}

impl Lane {
    /// 欄のビット数。
    ///
    /// # 契約
    /// - 後: 8・16・32・64 @test(sse_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(Self[@l]) -> u32[if l == Lane::B { 8 } else if l == Lane::W { 16 } else if l == Lane::D { 32 } else { 64 }])]
    pub const fn bits(self) -> u32 {
        match self {
            Lane::B => 8,
            Lane::W => 16,
            Lane::D => 32,
            Lane::Q => 64,
        }
    }
}

/// 欄ごとの整数の二項演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Int {
    /// 足し算 (回る、PADD)。
    Add,
    /// 引き算 (回る、PSUB)。
    Sub,
    /// 符号つきの飽和の足し算 (PADDS)。
    AddSigned,
    /// 符号なしの飽和の足し算 (PADDUS)。
    AddUnsigned,
    /// 符号つきの飽和の引き算 (PSUBS)。
    SubSigned,
    /// 符号なしの飽和の引き算 (PSUBUS)。
    SubUnsigned,
    /// 等しければ全て 1 (PCMPEQ)。
    Equal,
    /// 符号つきで大きければ全て 1 (PCMPGT)。
    Greater,
    /// 下位 16 ビットの積 (PMULLW)。
    MulLow,
    /// 符号つきの積の上位 16 ビット (PMULHW)。
    MulHigh,
    /// 符号なしの積の上位 16 ビット (PMULHUW)。
    MulHighUnsigned,
    /// 符号なしの平均の切り上げ (PAVG)。
    Average,
    /// 符号なしの小さい方 (PMINUB)。
    MinUnsigned,
    /// 符号なしの大きい方 (PMAXUB)。
    MaxUnsigned,
    /// 符号つきの小さい方 (PMINSW)。
    MinSigned,
    /// 符号つきの大きい方 (PMAXSW)。
    MaxSigned,
}

/// 欄を並べ替える・混ぜる・詰める演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    /// 下半分の欄を交互に並べる (UNPCKLPS・UNPCKLPD・PUNPCKL*、欄の幅)。
    UnpackLow(Lane),
    /// 上半分の欄を交互に並べる (UNPCKHPS・UNPCKHPD・PUNPCKH*)。
    UnpackHigh(Lane),
    /// 符号つきで飽和して半分の幅へ詰める (PACKSSWB は W、PACKSSDW は D)。
    PackSigned(Lane),
    /// 符号なしで飽和して 8 ビットへ詰める (PACKUSWB)。
    PackUnsigned,
    /// 32 ビットの欄の積を 64 ビットで (PMULUDQ: 欄 0 と 2)。
    MulWide,
    /// 16 ビットの積を二つずつ足して 32 ビット (PMADDWD)。
    MulAdd,
    /// 8 ビットの差の絶対値の和 (PSADBW)。
    SumAbsDiff,
}

/// シフトの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shift {
    /// 左 (PSLL)。
    Left,
    /// 論理の右 (PSRL)。
    Right,
    /// 算術の右 (PSRA)。
    Arithmetic,
}

/// 二つの 128 ビットの値から一つを作り、一つ目のオペランドのレジスタへ書く命令 (計算は [`crate::sse::Mxcsr::binary`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    /// 浮動小数点の演算。
    Float(Float, Lanes),
    /// CVTSS2SD・CVTSD2SS: 最下位の欄を、この大きさからもう一方の大きさへ変換する (上の欄はそのまま)。
    Resize(Size),
    /// 欄の並びの変換 (CVTDQ2PS など)。
    Convert(Convert),
    /// ビットの演算。
    Bits(Bits),
    /// 欄ごとの整数の演算。
    Int(Int, Lane),
    /// 欄を並べ替える・混ぜる・詰める演算。
    Mix(Mix),
    /// 二つ目のオペランドの下位 64 ビットの数だけの、欄ごとのシフト。
    Shift(Shift, Lane),
    /// 即値で欄を選ぶ並べ替え。
    Shuffle(Shuffle, u8),
    /// SSE3 の演算。
    Sse3(Sse3),
}

impl Binary {
    /// 二つ目のオペランドがメモリのとき読むバイト数。16 なら番地は 16 の倍数でなければならない。
    ///
    /// # 契約
    /// - 後: スカラーの演算は欄の大きさ、CVTSS2SD は 4、CVTSD2SS・CVTPS2PD・CVTDQ2PD は 8、他は 16 @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v <= 16})]
    pub const fn bytes(self) -> u8 {
        match self {
            Binary::Float(_, lanes) => lanes.bytes(),
            Binary::Resize(Size::Single) => 4,
            Binary::Resize(Size::Double) | Binary::Convert(Convert::Packed(Size::Single) | Convert::IntsToDoubles) => 8,
            Binary::Convert(Convert::Packed(Size::Double) | Convert::DoublesToInts(_) | Convert::IntsToSingles | Convert::SinglesToInts(_))
            | Binary::Bits(_)
            | Binary::Int(..)
            | Binary::Mix(_)
            | Binary::Shift(..)
            | Binary::Shuffle(..) => 16,
            Binary::Sse3(op) => op.bytes(),
        }
    }

    /// オペランドが `dst` と `src` の命令。
    ///
    /// # 契約
    /// - 後: 同じ演算の [`Sse`] の命令 @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    pub const fn at(self, dst: RegBits, src: Xmm) -> Sse {
        match self {
            Binary::Float(op, lanes) => Sse::Float { op, lanes, dst, src },
            Binary::Resize(from) => Sse::Resize { from, dst, src },
            Binary::Convert(kind) => Sse::Convert { kind, dst, src },
            Binary::Bits(op) => Sse::Bits { op, dst, src },
            Binary::Int(op, lane) => Sse::Int { op, lane, dst, src },
            Binary::Mix(op) => Sse::Mix { op, dst, src },
            Binary::Shift(op, lane) => Sse::Shift { op, lane, dst, count: Count::Xmm(src) },
            Binary::Shuffle(kind, order) => Sse::Shuffle { kind, order, dst, src },
            Binary::Sse3(op) => Sse::Sse3 { op, dst, src },
        }
    }
}

/// シフトの量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 即値。
    Imm(u8),
    /// XMM かメモリの下位 64 ビット。
    Xmm(Xmm),
}

/// 並べ替えの形 (即値で欄を選ぶ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shuffle {
    /// SHUFPS: 下位 2 つの欄を一つ目から、上位 2 つを二つ目から選ぶ。
    Singles,
    /// SHUFPD: 下位の欄を一つ目から、上位を二つ目から選ぶ。
    Doubles,
    /// PSHUFD: 二つ目の 32 ビットの欄 4 つを選ぶ。
    Dwords,
    /// PSHUFLW: 下位 4 つの 16 ビットの欄を選び、上位 64 ビットはそのまま。
    LowWords,
    /// PSHUFHW: 上位 4 つの 16 ビットの欄を選び、下位 64 ビットはそのまま。
    HighWords,
}

/// 移す命令の向き。オペランドの二つともがメモリになることは無いので、命令は ModRM の reg の XMM と
/// r/m の `Xmm` を一つずつ持ち、どちらが書く先かをこれで表す (二つの `Xmm` を持つと `Op` が大きくなり、
/// 全ての命令の解読と実行で写す量が増える。試験 an_instruction_is_at_most_28_bytes)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// reg の XMM へ r/m から読む。
    Load,
    /// r/m へ reg の XMM を書く。
    Store,
}

impl Way {
    /// 書く先と読む元。
    ///
    /// # 契約
    /// - 後: `Load` なら (`xmm`, `other`)、`Store` なら (`other`, `xmm`) @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn ends(self, xmm: RegBits, other: Xmm) -> (Xmm, Xmm) {
        match self {
            Way::Load => (Xmm::Reg(xmm), other),
            Way::Store => (other, Xmm::Reg(xmm)),
        }
    }
}

/// 64 ビットの半分を動かす形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    /// MOVLPS・MOVLPD (メモリから下位へ) と MOVHLPS (二つ目の上位を下位へ)。
    LoadLow,
    /// MOVHPS・MOVHPD (メモリから上位へ) と MOVLHPS (二つ目の下位を上位へ)。
    LoadHigh,
    /// MOVLPS・MOVLPD (下位をメモリへ)。
    StoreLow,
    /// MOVHPS・MOVHPD (上位をメモリへ)。
    StoreHigh,
}
