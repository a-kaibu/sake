//! 0x0F 0x38 と 0x0F 0x3A で始まる SSSE3・SSE4.1 の命令 (0x66 の XMM の形)。

use sake_cpu::decode::Cursor;
use sake_cpu::decode::sse::Mandatory;
use sake_cpu::inst::sse::Int;

use crate::inst::sse::{Binary, Blend, Combine, Element, Extended, Lane, Pair, Sse, Way, Widening, Xmm};
use crate::state::XmmReg;

use super::{DecodeError, ModRm, Prefixes, modrm};

/// 二つの値から一つを作る命令。整数の小さい方・大きい方などは SSE2 の命令と同じ種類の欄の演算。
#[derive(Clone, Copy)]
enum Arithmetic {
    Lanes(Int, Lane),
    Extended(Extended),
}

/// 即値の無い命令 (0x0F 0x38 の後の番号)。
const fn without_immediate(number: u8) -> Option<Arithmetic> {
    use Arithmetic::{Extended as New, Lanes};
    Some(match number {
        0x00 => New(Extended::ShuffleBytes),
        0x01 => New(Extended::Horizontal(Combine::Add, Pair::Word)),
        0x02 => New(Extended::Horizontal(Combine::Add, Pair::Dword)),
        0x03 => New(Extended::HorizontalSaturating(Combine::Add)),
        0x04 => New(Extended::MulAddBytes),
        0x05 => New(Extended::Horizontal(Combine::Subtract, Pair::Word)),
        0x06 => New(Extended::Horizontal(Combine::Subtract, Pair::Dword)),
        0x07 => New(Extended::HorizontalSaturating(Combine::Subtract)),
        0x08 => New(Extended::Sign(Element::Byte)),
        0x09 => New(Extended::Sign(Element::Word)),
        0x0A => New(Extended::Sign(Element::Dword)),
        0x0B => New(Extended::MulHighRounded),
        0x1C => New(Extended::Absolute(Element::Byte)),
        0x1D => New(Extended::Absolute(Element::Word)),
        0x1E => New(Extended::Absolute(Element::Dword)),
        0x20 => New(Extended::SignExtend(Widening::ByteToWord)),
        0x21 => New(Extended::SignExtend(Widening::ByteToDword)),
        0x22 => New(Extended::SignExtend(Widening::ByteToQword)),
        0x23 => New(Extended::SignExtend(Widening::WordToDword)),
        0x24 => New(Extended::SignExtend(Widening::WordToQword)),
        0x25 => New(Extended::SignExtend(Widening::DwordToQword)),
        0x28 => New(Extended::MulWideSigned),
        0x29 => Lanes(Int::Equal, Lane::Q),
        0x2B => New(Extended::PackUnsignedWords),
        0x30 => New(Extended::ZeroExtend(Widening::ByteToWord)),
        0x31 => New(Extended::ZeroExtend(Widening::ByteToDword)),
        0x32 => New(Extended::ZeroExtend(Widening::ByteToQword)),
        0x33 => New(Extended::ZeroExtend(Widening::WordToDword)),
        0x34 => New(Extended::ZeroExtend(Widening::WordToQword)),
        0x35 => New(Extended::ZeroExtend(Widening::DwordToQword)),
        0x38 => Lanes(Int::MinSigned, Lane::B),
        0x39 => Lanes(Int::MinSigned, Lane::D),
        0x3A => Lanes(Int::MinUnsigned, Lane::W),
        0x3B => Lanes(Int::MinUnsigned, Lane::D),
        0x3C => Lanes(Int::MaxSigned, Lane::B),
        0x3D => Lanes(Int::MaxSigned, Lane::D),
        0x3E => Lanes(Int::MaxUnsigned, Lane::W),
        0x3F => Lanes(Int::MaxUnsigned, Lane::D),
        0x40 => Lanes(Int::MulLow, Lane::D),
        0x41 => New(Extended::MinPosition),
        _ => return None,
    })
}

/// 即値を持つ命令 (0x0F 0x3A の後の番号) の、即値 `control` を含めた演算。
const fn with_immediate(number: u8, control: u8) -> Option<Extended> {
    Some(match number {
        0x0C => Extended::Blend(Blend::Singles, control),
        0x0D => Extended::Blend(Blend::Doubles, control),
        0x0E => Extended::Blend(Blend::Words, control),
        0x0F => Extended::AlignRight(control),
        0x42 => Extended::SumsOfDifferences(control),
        _ => return None,
    })
}

impl ModRm {
    /// reg の欄を一つ目、rm の欄を二つ目にした命令。
    const fn arithmetic(&self, op: Arithmetic) -> Sse {
        let (dst, src) = (XmmReg::from_bits(self.reg), self.xmm_operand());
        match op {
            Arithmetic::Lanes(op, lane) => Sse::Binary { op: Binary::Int(op, lane), dst, src },
            Arithmetic::Extended(op) => Sse::Extended { op, dst, src },
        }
    }
}

/// 0x0F に続く `escape` (0x38 か 0x3A) の後の番号の命令を最後まで読み進め、その作用を返す。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`、0x66 の無い形 (MMX の SSSE3、CRC32 など) と扱わない番号は `Unsupported`、MOVNTDQA のレジスタの形は `Invalid`
/// - 後: SSSE3・SSE4.1 の命令 @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, escape: u8) -> Result<Sse, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn escaped(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, escape: u8) -> Result<Sse, DecodeError> {
    let number = cur.u8()?;
    if prefix != Mandatory::Op {
        return Err(DecodeError::Unsupported);
    }
    let modrm = modrm(cur, prefixes)?;
    if escape == 0x3A {
        // 即値を読む前に、扱う番号かを確かめる (扱わない番号は、続きが足りなくても `Unsupported`)。
        with_immediate(number, 0).ok_or(DecodeError::Unsupported)?;
        let control = cur.u8()?;
        let op = with_immediate(number, control).ok_or(DecodeError::Unsupported)?;
        return Ok(modrm.arithmetic(Arithmetic::Extended(op)));
    }
    // MOVNTDQA はメモリから 16 の倍数の番地を読むだけ。
    if number == 0x2A {
        return Ok(Sse::Move { aligned: true, way: Way::Load, xmm: XmmReg::from_bits(modrm.reg), other: Xmm::Mem(modrm.memory()?) });
    }
    Ok(modrm.arithmetic(without_immediate(number).ok_or(DecodeError::Unsupported)?))
}
