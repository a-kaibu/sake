//! x87 の命令のオペランドと演算の種類。

use crate::f80::Integer;
use crate::inst::MemRef;
use crate::state::RegBits;

/// FCOM 系の命令がスタックから下ろす回数 (0 から 2)。
#[flux_rs::alias(type PopCount = u8{v: v <= 2})]
pub type PopCount = u8;

/// メモリの浮動小数点数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Real {
    /// 単精度 (m32real)。
    F32,
    /// 倍精度 (m64real)。
    F64,
    /// 拡張精度 (m80real)。
    F80,
}

/// 演算の相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// ST(i)。
    St(RegBits),
    /// メモリの浮動小数点数。
    Real(MemRef, Real),
    /// メモリの符号つき整数。
    Int(MemRef, Integer),
    /// メモリの 18 桁の詰めた 10 進数 (10 バイト、FBLD・FBSTP)。
    Bcd(MemRef),
}

/// FNSTENV・FLDENV・FNSAVE・FRSTOR の環境の形 (Intel SDM 1 巻の図 8-9 から 8-12)。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 32 ビットの形 (環境 28 バイト、FNSAVE は 108 バイト)。
    Bits32,
    /// 16 ビットの形 (0x66 つき。環境 14 バイト、FNSAVE は 94 バイト)。
    Bits16,
    /// 実モードの 32 ビットの形 (28 バイト・108 バイト)。命令とデータの番地は線形番地で、語に分けて持つ。
    Real32,
    /// 実モードの 16 ビットの形 (14 バイト・94 バイト)。命令とデータの番地は線形番地の下位 20 ビットで、FOP もある。
    Real16,
}

impl Layout {
    /// 実モードの同じ幅の形。
    ///
    /// # 契約
    /// - 後: 同じ幅の、実モードの形 @test(real_mode_environments_hold_linear_addresses)
    #[must_use]
    pub const fn real(self) -> Layout {
        match self {
            Layout::Bits32 | Layout::Real32 => Layout::Real32,
            Layout::Bits16 | Layout::Real16 => Layout::Real16,
        }
    }
}

/// 四則。`SubR`・`DivR` は相手から引く・相手を割る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arith {
    /// 足し算。
    Add,
    /// 掛け算。
    Mul,
    /// 引き算 (`dst - src`)。
    Sub,
    /// 逆の引き算 (`src - dst`)。
    SubR,
    /// 割り算 (`dst / src`)。
    Div,
    /// 逆の割り算 (`src / dst`)。
    DivR,
}

impl Arith {
    /// 命令の中の 3 ビットの番号 (0 足し算、1 掛け算、4 引き算、5 逆の引き算、6 割り算、7 逆の割り算)。
    /// 2・3 (比べる) なら `None`。
    ///
    /// # 契約
    /// - 拒む: 番号 `bits & 7` が 2・3 (比べる) なら `None`
    /// - 後: 番号 `bits & 7` の演算 (0 足し算、1 掛け算、4 引き算、5 逆の引き算、6 割り算、7 逆の割り算) @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<Arith> {
        match bits & 7 {
            0 => Some(Arith::Add),
            1 => Some(Arith::Mul),
            4 => Some(Arith::Sub),
            5 => Some(Arith::SubR),
            6 => Some(Arith::Div),
            7 => Some(Arith::DivR),
            _ => None,
        }
    }

    /// 向きを入れ替えた演算 (`ST(i) op ST(0)` の形で、ST(i) を左に置く)。
    ///
    /// # 契約
    /// - 後: 向きを入れ替えた演算 (足し算・掛け算はそのまま、引き算と割り算は逆の形と入れ替える) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn reversed(self) -> Arith {
        match self {
            Arith::Add => Arith::Add,
            Arith::Mul => Arith::Mul,
            Arith::Sub => Arith::SubR,
            Arith::SubR => Arith::Sub,
            Arith::Div => Arith::DivR,
            Arith::DivR => Arith::Div,
        }
    }
}

/// 読み込む定数 (FLD1・FLDL2T・FLDL2E・FLDPI・FLDLG2・FLDLN2・FLDZ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    /// 1。
    One,
    /// log2(10)。
    Log2Ten,
    /// log2(e)。
    Log2E,
    /// π。
    Pi,
    /// log10(2)。
    Log10Two,
    /// ln(2)。
    Ln2,
    /// +0。
    Zero,
}

/// FCMOVcc の条件 (EFLAGS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveIf {
    /// CF = 1。
    Below,
    /// ZF = 1。
    Equal,
    /// CF = 1 か ZF = 1。
    BelowEqual,
    /// PF = 1。
    Unordered,
    /// CF = 0。
    NotBelow,
    /// ZF = 0。
    NotEqual,
    /// CF = 0 かつ ZF = 0。
    NotBelowEqual,
    /// PF = 0。
    NotUnordered,
}

/// ST(0) だけの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// FCHS。
    Negate,
    /// FABS。
    Abs,
    /// FSQRT。
    Sqrt,
    /// FRNDINT。
    Round,
}

/// 状態語を書く先 (FNSTSW)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTo {
    /// AX。
    Ax,
    /// メモリの 16 ビット。
    Mem(MemRef),
}

impl Operand {
    /// メモリの相手を番地 `addr` そのもの ([`MemRef::absolute`]) にした相手 (ST(i) はそのまま)。
    ///
    /// # 契約
    /// - 後: メモリの相手なら同じ形で番地が `addr` の相手、ST(i) ならそのまま @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn at_address(self, addr: u32) -> Operand {
        let mem = MemRef::absolute(addr);
        match self {
            Operand::St(i) => Operand::St(i),
            Operand::Real(_, real) => Operand::Real(mem, real),
            Operand::Int(_, integer) => Operand::Int(mem, integer),
            Operand::Bcd(_) => Operand::Bcd(mem),
        }
    }
}
