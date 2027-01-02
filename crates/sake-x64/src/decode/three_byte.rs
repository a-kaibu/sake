//! 0x0F 0x38 と 0x0F 0x3A で始まる SSSE3・SSE4.1 の命令 (0x66 の XMM の形)。

use sake_isa::Alignment;
use sake_cpu::decode::Cursor;
use sake_cpu::decode::sse::Mandatory;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Int;
use sake_cpu::sse::strings::Control;

use crate::inst::{Bmi, Op, Place};
use crate::inst::sse::{Binary, Blend, Choice, Combine, Element, Extended, Lane, Lanes, Lengths, Pair, Sse, StringCompare, StringOutput, Way, Widening, Xmm};
use crate::state::{Width, XmmReg};

use super::{DecodeError, ModRm, Prefixes, Rm, modrm};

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
        0x37 => Lanes(Int::Greater, Lane::Q),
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
        0xDB => New(Extended::AesInverseMix),
        0xDC => New(Extended::AesRound { decrypting: false, last: false }),
        0xDD => New(Extended::AesRound { decrypting: false, last: true }),
        0xDE => New(Extended::AesRound { decrypting: true, last: false }),
        0xDF => New(Extended::AesRound { decrypting: true, last: true }),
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
/// - 拒む: 読めなければ `TooLong` か `Short`、0x66 の無い形 (CRC32 など。接頭辞の無い SSSE3 は [`super::mmx::ssse3`]) と扱わない番号は `Unsupported`、MOVNTDQA のレジスタの形は `Invalid`
/// - 後: SSSE3・SSE4.1 の命令 @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, escape: u8) -> Result<Sse, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn escaped(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, escape: u8) -> Result<Sse, DecodeError> {
    let number = cur.u8()?;
    if prefix != Mandatory::Op {
        return Err(DecodeError::Unsupported);
    }
    let modrm = modrm(cur, prefixes)?;
    if escape == 0x3A { immediate(cur, prefixes, &modrm, number) } else { plain(&modrm, number) }
}

/// F2 の付いた 0x0F 0x38 の CRC32 (番号 F0 は 8 ビット、F1 はオペランドの幅を読む)。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`、他の番号は `Unsupported`
/// - 後: CRC32 の命令 @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cur — 読めた分だけ進む
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn crc32(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<Op, DecodeError> {
    let number = cur.u8()?;
    if !matches!(number, 0xF0 | 0xF1) {
        return Err(DecodeError::Unsupported);
    }
    let modrm = modrm(cur, prefixes)?;
    let width = prefixes.width(number);
    Ok(Op::Bits(Bmi::Crc32, width, modrm.full(), modrm.place(prefixes, width)))
}

/// 0x0F 0x38 の後の番号の命令。
fn plain(modrm: &ModRm, number: u8) -> Result<Sse, DecodeError> {
    let (xmm, other) = (XmmReg::from_bits(modrm.reg), modrm.xmm_operand());
    let by_sign = |choice| Sse::BlendBySign { choice, dst: xmm, src: other };
    Ok(match number {
        0x10 => by_sign(Choice::Bytes),
        0x14 => by_sign(Choice::Singles),
        0x15 => by_sign(Choice::Doubles),
        0x17 => Sse::Test { a: xmm, b: other },
        // MOVNTDQA はメモリから 16 の倍数の番地を読むだけ。
        0x2A => Sse::Move { alignment: Alignment::Sixteen, way: Way::Load, xmm, other: Xmm::Mem(modrm.memory()?) },
        _ => modrm.arithmetic(without_immediate(number).ok_or(DecodeError::Unsupported)?),
    })
}

/// レジスタなら 64 ビット全て、メモリならその番地 (読み書きする大きさは欄の幅)。
const fn whole(modrm: &ModRm, prefixes: &Prefixes) -> Place {
    modrm.place(prefixes, Width::W64)
}

/// 0x0F 0x3A の後の番号の、ModRM の後に即値を持つ命令。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, modrm: &ModRm, number: u8) -> Result<Sse, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn immediate(cur: &mut Cursor<'_>, prefixes: &Prefixes, modrm: &ModRm, number: u8) -> Result<Sse, DecodeError> {
    // 扱わない番号は、即値が足りなくても `Unsupported`。
    if !matches!(number, 0x08..=0x0F | 0x14..=0x17 | 0x20..=0x22 | 0x40..=0x42 | 0x44 | 0x60..=0x63 | 0xDF) {
        return Err(DecodeError::Unsupported);
    }
    let control = cur.u8()?;
    let xmm = XmmReg::from_bits(modrm.reg);
    let wide = if prefixes.rex.w { Lane::Q } else { Lane::D };
    let extract = |lane| Sse::Extract { lane, dst: whole(modrm, prefixes), src: xmm, index: control };
    let insert = |lane| Sse::Insert { lane, dst: xmm, src: whole(modrm, prefixes), index: control };
    let binary = |op| modrm.arithmetic(Arithmetic::Extended(op));
    let other = modrm.xmm_operand();
    let round = |lanes| Sse::Round { lanes, control, dst: xmm, src: other };
    let dot = |size| Sse::DotProduct { size, control, dst: xmm, src: other };
    Ok(match number {
        0x08 => round(Lanes::Ps),
        0x09 => round(Lanes::Pd),
        0x0A => round(Lanes::Ss),
        0x0B => round(Lanes::Sd),
        0x40 => dot(Size::Single),
        0x41 => dot(Size::Double),
        0x0C => binary(Extended::Blend(Blend::Singles, control)),
        0x0D => binary(Extended::Blend(Blend::Doubles, control)),
        0x0E => binary(Extended::Blend(Blend::Words, control)),
        0x0F => binary(Extended::AlignRight(control)),
        0x14 => extract(Lane::B),
        0x15 => extract(Lane::W),
        0x16 => extract(wide),
        // EXTRACTPS は REX.W があっても 32 ビット。
        0x17 => extract(Lane::D),
        0x20 => insert(Lane::B),
        // メモリの形は欄を選ぶ 2 ビットを持たず、読んだ 32 ビットを置く。
        0x21 => binary(Extended::InsertSingle(match modrm.rm {
            Rm::Reg(_) => control,
            Rm::Mem(_) => control & 0x3F,
        })),
        0x22 => insert(wide),
        0x42 => binary(Extended::SumsOfDifferences(control)),
        0x44 => binary(Extended::CarrylessMultiply(control)),
        0xDF => binary(Extended::AesKeyAssist(control)),
        // PCMPESTRM・PCMPESTRI・PCMPISTRM・PCMPISTRI。REX.W は長さのレジスタの幅 (PCMPISTRx では働かない)。
        0x60..=0x63 => Sse::CompareStrings(StringCompare {
            control: Control(control),
            lengths: if number < 0x62 { Lengths::Registers(if prefixes.rex.w { Width::W64 } else { Width::W32 }) } else { Lengths::Terminated },
            output: if number & 1 == 0 { StringOutput::Mask } else { StringOutput::Index },
            a: xmm,
            b: other,
        }),
        _ => return Err(DecodeError::Unsupported),
    })
}
