//! 小数の演算の形: 要素の並び、演算、比較の述語。

use sake_isa::QuietNan;

use crate::ieee::Size;
use crate::inst::MemRef;
use crate::state::RegBits;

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
    #[must_use]
    pub(crate) const fn from_imm(imm: u8) -> Predicate {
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

    /// 静かな NaN の扱い。
    ///
    /// # 契約
    /// - 後: 大小を問う述語 (LT・LE・NLT・NLE) なら無効な演算にする @test(predicates_hold_for_the_orders_of_the_manual)
    #[must_use]
    pub const fn quiet(self) -> QuietNan {
        match self {
            Predicate::Less | Predicate::LessEqual | Predicate::NotLess | Predicate::NotLessEqual => QuietNan::Raises,
            Predicate::Equal | Predicate::Unordered | Predicate::NotEqual | Predicate::Ordered => QuietNan::Passes,
        }
    }
}
