//! SSE・SSE2 の命令の意味定義 (XMM レジスタの形。MMX のレジスタの形は扱わない)。
//!
//! XMM レジスタは 128 ビットで、下位から 32 ビット (単精度・整数) か 64 ビット (倍精度・整数) の欄に分ける。
//! スカラーの演算は最下位の欄だけを計算し、他の欄は一つ目のオペランドのまま残す。

use crate::ieee::Size;
use crate::inst::MemRef;
use crate::state::{RegBits, RegRef};

/// XMM レジスタかメモリのオペランド (ModRM の r/m の側)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xmm {
    /// XMM0 から XMM7。
    Reg(RegBits),
    /// メモリ。
    Mem(MemRef),
}

/// 浮動小数点の欄の並び。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lanes {
    /// 最下位の単精度一つ (SS)。
    Ss,
    /// 最下位の倍精度一つ (SD)。
    Sd,
    /// 単精度 4 つ (PS)。
    Ps,
    /// 倍精度 2 つ (PD)。
    Pd,
}

impl Lanes {
    /// 大きさ `size` のスカラーの並び。
    ///
    /// # 契約
    /// - 後: 単精度なら SS、倍精度なら SD @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
    #[must_use]
    pub const fn scalar(size: Size) -> Lanes {
        match size {
            Size::Single => Lanes::Ss,
            Size::Double => Lanes::Sd,
        }
    }

    /// 大きさ `size` のパックの並び。
    ///
    /// # 契約
    /// - 後: 単精度なら PS、倍精度なら PD @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
    #[must_use]
    pub const fn packed(size: Size) -> Lanes {
        match size {
            Size::Single => Lanes::Ps,
            Size::Double => Lanes::Pd,
        }
    }

    /// 欄の大きさ。
    ///
    /// # 契約
    /// - 後: SS・PS は単精度、SD・PD は倍精度 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn size(self) -> Size {
        match self {
            Lanes::Ss | Lanes::Ps => Size::Single,
            Lanes::Sd | Lanes::Pd => Size::Double,
        }
    }

    /// 計算する欄の数。
    ///
    /// # 契約
    /// - 後: SS・SD は 1、PS は 4、PD は 2 @test(sse_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(Self[@l]) -> u32[if l == Lanes::Ps { 4 } else if l == Lanes::Pd { 2 } else { 1 }])]
    pub const fn count(self) -> u32 {
        match self {
            Lanes::Ss | Lanes::Sd => 1,
            Lanes::Ps => 4,
            Lanes::Pd => 2,
        }
    }

    /// メモリのオペランドのバイト数 (スカラーは欄一つ、パックは 16)。
    ///
    /// # 契約
    /// - 後: SS は 4、SD は 8、PS・PD は 16 @test(sse_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(Self[@l]) -> u8[if l == Lanes::Ss { 4 } else if l == Lanes::Sd { 8 } else { 16 }])]
    pub const fn bytes(self) -> u8 {
        match self {
            Lanes::Ss => 4,
            Lanes::Sd => 8,
            Lanes::Ps | Lanes::Pd => 16,
        }
    }
}

/// 浮動小数点の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    /// 足し算 (ADD)。
    Add,
    /// 引き算 (SUB)。
    Sub,
    /// 掛け算 (MUL)。
    Mul,
    /// 割り算 (DIV)。
    Div,
    /// 小さい方 (MIN)。
    Min,
    /// 大きい方 (MAX)。
    Max,
    /// 平方根 (SQRT)。
    Sqrt,
    /// 逆数の近似 (RCP、単精度だけ)。
    Rcp,
    /// 平方根の逆数の近似 (RSQRT、単精度だけ)。
    Rsqrt,
    /// 比較 (CMPPS・CMPPD・CMPSS・CMPSD): 述語が成り立つ欄を全て 1、成り立たない欄を全て 0。
    Compare(Predicate),
}

/// CMPPS などの述語 (即値の下位 3 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Predicate {
    /// 等しい (EQ)。
    Equal,
    /// 小さい (LT)。
    Less,
    /// 小さいか等しい (LE)。
    LessEqual,
    /// 順序が無い (UNORD: どちらかが NaN)。
    Unordered,
    /// 等しくない (NEQ: 順序が無いときも)。
    NotEqual,
    /// 小さくない (NLT: 順序が無いときも)。
    NotLess,
    /// 小さくも等しくもない (NLE: 順序が無いときも)。
    NotLessEqual,
    /// 順序がある (ORD: どちらも NaN でない)。
    Ordered,
}

impl Predicate {
    /// 番号の順の全ての述語。
    pub const ALL: [Predicate; 8] = [
        Predicate::Equal,
        Predicate::Less,
        Predicate::LessEqual,
        Predicate::Unordered,
        Predicate::NotEqual,
        Predicate::NotLess,
        Predicate::NotLessEqual,
        Predicate::Ordered,
    ];

    /// 即値 `imm` の下位 3 ビットの番号の述語。
    ///
    /// # 契約
    /// - 後: 番号 `imm & 7` の述語 @test(predicates_hold_for_the_orders_of_the_manual)
    ///
    /// 篩型で絞らない: 即値は下位 3 ビットだけを見るので全ての値を受け付ける
    #[must_use]
    #[flux_rs::spec(fn(u8) -> Predicate)]
    pub const fn from_imm(imm: u8) -> Predicate {
        match imm & 7 {
            0 => Predicate::Equal,
            1 => Predicate::Less,
            2 => Predicate::LessEqual,
            3 => Predicate::Unordered,
            4 => Predicate::NotEqual,
            5 => Predicate::NotLess,
            6 => Predicate::NotLessEqual,
            _ => Predicate::Ordered,
        }
    }

    /// 番号 (SMT の問いの種類の番号にも使う)。
    ///
    /// # 契約
    /// - 後: 述語の番号 (0 から 7) @flux @test(predicates_hold_for_the_orders_of_the_manual)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v < 8})]
    pub const fn number(self) -> u32 {
        match self {
            Predicate::Equal => 0,
            Predicate::Less => 1,
            Predicate::LessEqual => 2,
            Predicate::Unordered => 3,
            Predicate::NotEqual => 4,
            Predicate::NotLess => 5,
            Predicate::NotLessEqual => 6,
            Predicate::Ordered => 7,
        }
    }

    /// 二つの値の順序 `order` (どちらかが NaN なら `None`) で成り立つか。
    ///
    /// # 契約
    /// - 後: 述語が `order` で成り立てば真 (NEQ・NLT・NLE・UNORD は順序が無いときも真) @test(predicates_hold_for_the_orders_of_the_manual)
    #[must_use]
    pub const fn holds(self, order: Option<core::cmp::Ordering>) -> bool {
        use core::cmp::Ordering::{Equal, Greater, Less};
        match self {
            Predicate::Equal => matches!(order, Some(Equal)),
            Predicate::Less => matches!(order, Some(Less)),
            Predicate::LessEqual => matches!(order, Some(Less | Equal)),
            Predicate::Unordered => order.is_none(),
            Predicate::NotEqual => !matches!(order, Some(Equal)),
            Predicate::NotLess => !matches!(order, Some(Less)),
            Predicate::NotLessEqual => matches!(order, None | Some(Greater)),
            Predicate::Ordered => order.is_some(),
        }
    }

    /// 静かな NaN でも無効な演算になるか。
    ///
    /// # 契約
    /// - 後: 大小を問う述語 (LT・LE・NLT・NLE) なら真 @test(predicates_hold_for_the_orders_of_the_manual)
    #[must_use]
    pub const fn signaling(self) -> bool {
        match self {
            Predicate::Less | Predicate::LessEqual | Predicate::NotLess | Predicate::NotLessEqual => true,
            Predicate::Equal | Predicate::Unordered | Predicate::NotEqual | Predicate::Ordered => false,
        }
    }
}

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
    /// CVTPS2DQ・CVTTPS2DQ: 単精度 4 つから整数 4 つ (`truncate` なら 0 の方向)。
    SinglesToInts(bool),
    /// CVTDQ2PD: 下位の整数 2 つから倍精度 2 つ。
    IntsToDoubles,
    /// CVTPD2DQ・CVTTPD2DQ: 倍精度 2 つから下位の整数 2 つ (上は 0、`truncate` なら 0 の方向)。
    DoublesToInts(bool),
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

/// SSE・SSE2 の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sse {
    /// 128 ビットを動かす (MOVAPS・MOVUPS・MOVAPD・MOVUPD・MOVDQA・MOVDQU・MOVNTPS・MOVNTPD・MOVNTDQ)。
    /// `aligned` ならメモリの番地が 16 の倍数でなければ #GP。
    Move {
        /// 揃った番地だけを許す。
        aligned: bool,
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: RegBits,
        /// ModRM の r/m (XMM かメモリ)。
        other: Xmm,
    },
    /// MOVSS・MOVSD: レジスタの間なら最下位の欄だけ、メモリから読むなら上の欄を 0、メモリへは最下位の欄だけ。
    MoveScalar {
        /// 欄の大きさ。
        size: Size,
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: RegBits,
        /// ModRM の r/m (XMM かメモリ)。
        other: Xmm,
    },
    /// 64 ビットの半分を動かす。
    MoveHalf {
        /// 形。
        half: Half,
        /// XMM レジスタ。
        xmm: RegBits,
        /// 相手 (読み書きするメモリか、MOVHLPS・MOVLHPS の二つ目のレジスタ)。
        other: Xmm,
    },
    /// MOVD xmm, r/m32 (上を 0)。
    MoveToXmm {
        /// 書く XMM。
        xmm: RegBits,
        /// 読む 32 ビットのレジスタかメモリ。
        src: crate::inst::Place,
    },
    /// MOVD r/m32, xmm (最下位の 32 ビット)。
    MoveFromXmm {
        /// 書く 32 ビットのレジスタかメモリ。
        dst: crate::inst::Place,
        /// 読む XMM。
        xmm: RegBits,
    },
    /// MOVQ xmm, xmm/m64 (下位 64 ビット、上を 0) と MOVQ xmm/m64, xmm (メモリへは 64 ビット、レジスタへは上を 0)。
    MoveQuad {
        /// 向き (`xmm` へ読むか、`other` へ書くか)。
        way: Way,
        /// ModRM の reg の XMM。
        xmm: RegBits,
        /// ModRM の r/m (XMM かメモリ)。
        other: Xmm,
    },
    /// MOVNTI m32, r32 (メモリへ書くだけ)。
    StoreInt {
        /// 書くメモリ。
        dst: MemRef,
        /// 書くレジスタ。
        src: RegRef,
    },
    /// 浮動小数点の演算。
    Float {
        /// 演算。
        op: Float,
        /// 欄の並び。
        lanes: Lanes,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// ビットの演算 (128 ビット)。
    Bits {
        /// 演算。
        op: Bits,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// COMISS・COMISD (`signaling`)・UCOMISS・UCOMISD: 最下位の欄を比べて ZF・PF・CF を書く (OF・SF・AF は 0)。
    CompareFlags {
        /// 大きさ。
        size: Size,
        /// 静かな NaN でも無効な演算 (COMIS)。
        signaling: bool,
        /// 一つ目。
        a: RegBits,
        /// 二つ目。
        b: Xmm,
    },
    /// 変換で XMM へ書く (整数のレジスタへ書く変換は [`Sse::ConvertToInt`])。
    Convert {
        /// 変換。
        kind: Convert,
        /// 書く XMM。
        dst: RegBits,
        /// 読む元。
        src: Xmm,
    },
    /// CVTSS2SD・CVTSD2SS: 最下位の欄の大きさを変える (上の欄はそのまま)。
    Resize {
        /// 読む欄の大きさ (書く欄はもう一方の大きさ)。
        from: Size,
        /// 書く XMM。
        dst: RegBits,
        /// 読む元。
        src: Xmm,
    },
    /// CVTSI2SS・CVTSI2SD: 32 ビットの整数から最下位の欄へ。
    ConvertFromInt {
        /// 大きさ。
        size: Size,
        /// 書く XMM。
        dst: RegBits,
        /// 読む 32 ビットのレジスタかメモリ。
        src: crate::inst::Place,
    },
    /// CVTSS2SI・CVTSD2SI・CVTTSS2SI・CVTTSD2SI: 最下位の欄から 32 ビットの整数のレジスタへ。
    ConvertToInt {
        /// 大きさ。
        size: Size,
        /// 0 の方向へ切り捨てる (CVTT)。
        truncate: bool,
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む元。
        src: Xmm,
    },
    /// 欄ごとの整数の演算。
    Int {
        /// 演算。
        op: Int,
        /// 欄の幅。
        lane: Lane,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// 欄を並べ替える・混ぜる・詰める演算。
    Mix {
        /// 演算。
        op: Mix,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// 欄ごとのシフト (欄の幅を越える量は、論理なら 0、算術なら符号で埋める)。
    Shift {
        /// 向き。
        op: Shift,
        /// 欄の幅。
        lane: Lane,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 量。
        count: Count,
    },
    /// PSLLDQ・PSRLDQ: 128 ビットをバイト単位でずらす (16 以上は全て 0)。
    ShiftBytes {
        /// 左へずらす。
        left: bool,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// バイト数。
        count: u8,
    },
    /// 即値で欄を選ぶ並べ替え。
    Shuffle {
        /// 形。
        kind: Shuffle,
        /// 即値。
        order: u8,
        /// 一つ目のオペランドと結果。
        dst: RegBits,
        /// 二つ目のオペランド。
        src: Xmm,
    },
    /// MOVMSKPS・MOVMSKPD・PMOVMSKB: 欄の最上位のビットを集めて 32 ビットのレジスタへ (上は 0)。
    MoveMask {
        /// 欄の幅 (D は MOVMSKPS、Q は MOVMSKPD、B は PMOVMSKB)。
        lane: Lane,
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む XMM。
        src: RegBits,
    },
    /// PEXTRW: 16 ビットの欄 (即値の下位 3 ビット) を 32 ビットのレジスタへ (上は 0)。
    ExtractWord {
        /// 書くレジスタ。
        dst: RegRef,
        /// 読む XMM。
        src: RegBits,
        /// 欄。
        index: u8,
    },
    /// PINSRW: 32 ビットのレジスタの下位 16 ビットかメモリの 16 ビットを欄 (即値の下位 3 ビット) へ。
    InsertWord {
        /// 書く XMM。
        dst: RegBits,
        /// 読むレジスタかメモリ。
        src: crate::inst::Place,
        /// 欄。
        index: u8,
    },
    /// MASKMOVDQU: 二つ目のバイトの最上位のビットが立つバイトだけ、一つ目のバイトを DS:EDI (セグメントの上書きと
    /// 番地の幅に従う) へ書く。
    MaskedStore {
        /// 書くバイト。
        src: RegBits,
        /// 選ぶ印。
        mask: RegBits,
        /// 書く先 (基底 EDI のメモリのオペランド)。
        at: MemRef,
    },
    /// LDMXCSR: メモリの 32 ビットを MXCSR へ (予約のビットが立っていれば #GP)。
    LoadControl(MemRef),
    /// STMXCSR: MXCSR をメモリへ。
    StoreControl(MemRef),
    /// FXSAVE: x87 と SSE の状態を 512 バイトの像としてメモリへ (番地が 16 の倍数でなければ #GP)。
    SaveAll(MemRef),
    /// FXRSTOR: 512 バイトの像から x87 と SSE の状態を戻す (番地が 16 の倍数でなければ #GP、MXCSR の予約のビットが立っていれば #GP)。
    RestoreAll(MemRef),
    /// PREFETCH*・LFENCE・MFENCE・SFENCE: 一つの CPU の上の結果は変わらない (PREFETCH の番地は読めなくても例外にならない)。
    Hint,
    /// CLFLUSH: キャッシュの行を書き戻す。一つの CPU の上の結果は変わらないが、番地を読めなければ読み出しと同じ例外。
    Flush(MemRef),
}

#[cfg(test)]
mod tests {
    use super::Predicate;

    /// 述語の番号と意味は、マニュアルの表 (CMPPD の imm8) を Rust の f64 の比較で書いたものと、全ての順序で同じ。
    #[test]
    fn predicates_hold_for_the_orders_of_the_manual() {
        let manual: [(fn(f64, f64) -> bool, bool); 8] = [
            (|a, b| a == b, false),
            (|a, b| a < b, true),
            (|a, b| a <= b, true),
            (|a, b| a.is_nan() || b.is_nan(), false),
            (|a, b| a != b, false),
            (|a, b| a.is_nan() || b.is_nan() || a >= b, true),
            (|a, b| a.is_nan() || b.is_nan() || a > b, true),
            (|a, b| !(a.is_nan() || b.is_nan()), false),
        ];
        for ((imm, predicate), (holds, signaling)) in (0u8..).zip(Predicate::ALL).zip(manual) {
            assert_eq!(Predicate::from_imm(imm), predicate);
            assert_eq!(Predicate::from_imm(imm | 0xF8), predicate, "上位のビットは見ない");
            assert_eq!(predicate.number(), u32::from(imm));
            assert_eq!(predicate.signaling(), signaling, "{predicate:?}");
            for (a, b) in [(1.0, 2.0), (2.0, 1.0), (1.0, 1.0), (0.0, -0.0), (f64::NAN, 1.0), (1.0, f64::NAN), (f64::NAN, f64::NAN), (f64::INFINITY, f64::NEG_INFINITY)] {
                assert_eq!(predicate.holds(a.partial_cmp(&b)), holds(a, b), "{predicate:?} {a} {b}");
            }
        }
    }
}
