//! 要素ごとの演算の命令の解読。

use crate::inst::sse::{Binary, Bits, Int, Lane, Mix, Shift};

/// 欄ごとの演算の命令の番号の意味 (0x66 の XMM の形と、接頭辞の無い MMX の形で同じ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lanewise {
    /// 欄ごとの整数の演算。
    Int(Int, Lane),
    /// 並べ替え・混ぜ・詰め。
    Mix(Mix),
    /// ビットの演算。
    Bits(Bits),
    /// レジスタかメモリの量でのシフト。
    Shift(Shift, Lane),
}

impl Lanewise {
    /// 0x0F の後の番号 `opcode` が欄ごとの演算の命令なら、その意味 (PUNPCKLQDQ・PUNPCKHQDQ の 0x6C・0x6D も含む。
    /// MMX の形に無いことは使い手が調べる)。
    ///
    /// # 契約
    /// - 後: 0x60 から 0x6D、0x74 から 0x76、0xD1 から 0xD5、0xD8 から 0xEF (0xE6・0xE7 を除く)、0xF1 から 0xF6、0xF8 から 0xFE なら `Some`、他は `None` @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
    #[must_use]
    pub const fn of(opcode: u8) -> Option<Lanewise> {
        use Lanewise::{Bits as B, Int as I, Mix as M, Shift as S};
        Some(match opcode {
            0x60 => M(Mix::UnpackLow(Lane::B)),
            0x61 => M(Mix::UnpackLow(Lane::W)),
            0x62 => M(Mix::UnpackLow(Lane::D)),
            0x63 => M(Mix::PackSigned(Lane::W)),
            0x64 => I(Int::Greater, Lane::B),
            0x65 => I(Int::Greater, Lane::W),
            0x66 => I(Int::Greater, Lane::D),
            0x67 => M(Mix::PackUnsigned),
            0x68 => M(Mix::UnpackHigh(Lane::B)),
            0x69 => M(Mix::UnpackHigh(Lane::W)),
            0x6A => M(Mix::UnpackHigh(Lane::D)),
            0x6B => M(Mix::PackSigned(Lane::D)),
            0x6C => M(Mix::UnpackLow(Lane::Q)),
            0x6D => M(Mix::UnpackHigh(Lane::Q)),
            0x74 => I(Int::Equal, Lane::B),
            0x75 => I(Int::Equal, Lane::W),
            0x76 => I(Int::Equal, Lane::D),
            0xD1 => S(Shift::Right, Lane::W),
            0xD2 => S(Shift::Right, Lane::D),
            0xD3 => S(Shift::Right, Lane::Q),
            0xD4 => I(Int::Add, Lane::Q),
            0xD5 => I(Int::MulLow, Lane::W),
            0xD8 => I(Int::SubUnsigned, Lane::B),
            0xD9 => I(Int::SubUnsigned, Lane::W),
            0xDA => I(Int::MinUnsigned, Lane::B),
            0xDB => B(Bits::And),
            0xDC => I(Int::AddUnsigned, Lane::B),
            0xDD => I(Int::AddUnsigned, Lane::W),
            0xDE => I(Int::MaxUnsigned, Lane::B),
            0xDF => B(Bits::AndNot),
            0xE0 => I(Int::Average, Lane::B),
            0xE1 => S(Shift::Arithmetic, Lane::W),
            0xE2 => S(Shift::Arithmetic, Lane::D),
            0xE3 => I(Int::Average, Lane::W),
            0xE4 => I(Int::MulHighUnsigned, Lane::W),
            0xE5 => I(Int::MulHigh, Lane::W),
            0xE8 => I(Int::SubSigned, Lane::B),
            0xE9 => I(Int::SubSigned, Lane::W),
            0xEA => I(Int::MinSigned, Lane::W),
            0xEB => B(Bits::Or),
            0xEC => I(Int::AddSigned, Lane::B),
            0xED => I(Int::AddSigned, Lane::W),
            0xEE => I(Int::MaxSigned, Lane::W),
            0xEF => B(Bits::Xor),
            0xF1 => S(Shift::Left, Lane::W),
            0xF2 => S(Shift::Left, Lane::D),
            0xF3 => S(Shift::Left, Lane::Q),
            0xF4 => M(Mix::MulWide),
            0xF5 => M(Mix::MulAdd),
            0xF6 => M(Mix::SumAbsDiff),
            0xF8 => I(Int::Sub, Lane::B),
            0xF9 => I(Int::Sub, Lane::W),
            0xFA => I(Int::Sub, Lane::D),
            0xFB => I(Int::Sub, Lane::Q),
            0xFC => I(Int::Add, Lane::B),
            0xFD => I(Int::Add, Lane::W),
            0xFE => I(Int::Add, Lane::D),
            _ => return None,
        })
    }
}

/// 欄ごとの演算は、二つのオペランドの演算の一部。
impl From<Lanewise> for Binary {
    fn from(op: Lanewise) -> Binary {
        match op {
            Lanewise::Int(op, lane) => Binary::Int(op, lane),
            Lanewise::Mix(op) => Binary::Mix(op),
            Lanewise::Bits(op) => Binary::Bits(op),
            Lanewise::Shift(op, lane) => Binary::Shift(op, lane),
        }
    }
}
