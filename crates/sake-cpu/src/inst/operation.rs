//! 命令の行う演算の種類。

use sake_isa::Sign;
use crate::state::RegRef;
use super::{AddrSize, Place};

/// 二項の算術・論理演算。命令の中の 3 ビットの番号の順。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alu {
    /// 加算。
    Add,
    /// 論理和。
    Or,
    /// キャリーつき加算。
    Adc,
    /// ボローつき減算。
    Sbb,
    /// 論理積。
    And,
    /// 減算。
    Sub,
    /// 排他的論理和。
    Xor,
    /// 比較 (減算のフラグだけ)。
    Cmp,
}

impl Alu {
    /// 命令の中の 3 ビットの番号から決める。
    ///
    /// # 契約
    /// - 後: 3 ビットの番号 `bits & 7` の演算 (0 ADD、1 OR、2 ADC、3 SBB、4 AND、5 SUB、6 XOR、7 CMP) @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    #[flux_rs::spec(fn(bits: u8[@b]) -> Alu[
        if b % 8 == 0 { Alu::Add } else if b % 8 == 1 { Alu::Or } else if b % 8 == 2 { Alu::Adc } else if b % 8 == 3 { Alu::Sbb }
        else if b % 8 == 4 { Alu::And } else if b % 8 == 5 { Alu::Sub } else if b % 8 == 6 { Alu::Xor } else { Alu::Cmp }
    ])]
    pub const fn from_bits(bits: u8) -> Alu {
        match bits % 8 {
            0 => Alu::Add,
            1 => Alu::Or,
            2 => Alu::Adc,
            3 => Alu::Sbb,
            4 => Alu::And,
            5 => Alu::Sub,
            6 => Alu::Xor,
            _ => Alu::Cmp,
        }
    }
}

/// 単項の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// 1 を足す。
    Inc,
    /// 1 を引く。
    Dec,
    /// ビットを反転する。フラグは変えない。
    Not,
    /// 符号を反転する。
    Neg,
}

/// 累算器を使う掛け算・割り算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MulDiv {
    /// 符号なしの掛け算。
    Mul,
    /// 符号つきの掛け算。
    Imul,
    /// 符号なしの割り算。
    Div,
    /// 符号つきの割り算。
    Idiv,
}

impl MulDiv {
    /// 値を符号つきと見るか。
    ///
    /// # 契約
    /// - 後: IMUL と IDIV だけが符号つき
    #[must_use]
    pub const fn sign(self) -> Sign {
        match self {
            MulDiv::Mul | MulDiv::Div => Sign::Unsigned,
            MulDiv::Imul | MulDiv::Idiv => Sign::Signed,
        }
    }
}

/// シフトの回数の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 即値。
    Imm(u8),
    /// CL。
    Cl,
}

/// ビット検査の後の操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitOp {
    /// 検査だけ。
    Test,
    /// 1 にする。
    Set,
    /// 0 にする。
    Reset,
    /// 反転する。
    Complement,
}

/// ビット検査のビット番号の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitIndex {
    /// レジスタ。メモリが相手なら、幅を超える番号は隣の語を指す。
    Reg(RegRef),
    /// 即値。幅で割った余りを使う。
    Imm(u8),
}

/// フラグを直接変える命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagOp {
    /// CF = 0
    Clc,
    /// CF = 1
    Stc,
    /// CF を反転
    Cmc,
    /// DF = 0
    Cld,
    /// DF = 1
    Std,
}

/// 分岐先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 命令で決まるアドレス。
    Direct(u32),
    /// 場所の内容。
    Indirect(Place),
}

/// ECX を数える分岐。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopKind {
    /// ECX を減らし、0 でなければ分岐。
    Loop,
    /// ECX を減らし、0 でなく ZF = 1 なら分岐。
    Loope,
    /// ECX を減らし、0 でなく ZF = 0 なら分岐。
    Loopne,
    /// ECX が 0 なら分岐 (ECX は変えない)。
    Jecxz,
}

impl LoopKind {
    /// 命令の前の数 `counter` (番地の幅の CX か ECX) と ZF から、命令の後の数と、分岐するかを決める。
    ///
    /// # 契約
    /// - 後: JCXZ・JECXZ は数を変えず、0 なら分岐。他は 1 減らし (番地の幅で回る)、0 でなく ZF の条件も成り立てば分岐 @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn count(self, counter: u32, zero: bool, addr: AddrSize) -> (u32, bool) {
        let left = counter.wrapping_sub(1) & addr.mask();
        match self {
            LoopKind::Jecxz => (counter, counter == 0),
            LoopKind::Loop => (left, left != 0),
            LoopKind::Loope => (left, left != 0 && zero),
            LoopKind::Loopne => (left, left != 0 && !zero),
        }
    }
}

/// 文字列命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrOp {
    /// `[EDI] = [ESI]`
    Movs,
    /// `[ESI]` と `[EDI]` を比べる。
    Cmps,
    /// `[EDI] = 累算器`
    Stos,
    /// `累算器 = [ESI]`
    Lods,
    /// 累算器と `[EDI]` を比べる。
    Scas,
}

/// 文字列命令の繰り返し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rep {
    /// 一度だけ。
    None,
    /// ECX が 0 になるまで (比較では ZF = 1 の間)。
    Rep,
    /// ECX が 0 になるまで、ZF = 0 の間 (比較だけ)。
    Repne,
}

impl StrOp {
    /// 回ごとに (ESI, EDI) を進めるか。
    ///
    /// # 契約
    /// - 後: 回ごとに (ESI, EDI) を進めるか (MOVS・CMPS は両方、STOS・SCAS は EDI だけ、LODS は ESI だけ) @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn pointers(self) -> (bool, bool) {
        match self {
            StrOp::Movs | StrOp::Cmps => (true, true),
            StrOp::Stos | StrOp::Scas => (false, true),
            StrOp::Lods => (true, false),
        }
    }

    /// 繰り返しを続けるための ZF の値 (ECX が 0 でないことに加えて)。比べる命令の REP なら 1、
    /// REPNE なら 0。それ以外は ZF を見ない。
    ///
    /// # 契約
    /// - 拒む: 比べる命令でないか、繰り返さないなら `None` (ZF を見ない)
    /// - 後: 繰り返しを続けるための ZF の値 (比べる命令の REP なら 1、REPNE なら 0) @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn repeat_while(self, rep: Rep) -> Option<bool> {
        match (self, rep) {
            (StrOp::Cmps | StrOp::Scas, Rep::Rep) => Some(true),
            (StrOp::Cmps | StrOp::Scas, Rep::Repne) => Some(false),
            (StrOp::Cmps | StrOp::Scas, Rep::None) | (StrOp::Movs | StrOp::Stos | StrOp::Lods, _) => None,
        }
    }
}
