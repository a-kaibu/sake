//! 0x0F で始まる MMX の命令 (MM レジスタを読み書きする形と EMMS)。
//!
//! 接頭辞の無い 0x60 から 0x7F・0xC4・0xC5・0xD0 から 0xFE の番号は MMX の命令か、定義されていない命令 (#UD) になる
//! (0x78 から 0x7D は MMX の番号でない)。他に、接頭辞の無いか 0x66 の 0x2A・0x2C・0x2D (CVTPI2PS・CVTPI2PD・
//! CVTTPS2PI・CVTTPD2PI・CVTPS2PI・CVTPD2PI) と、F3・F2 の 0xD6 (MOVQ2DQ・MOVDQ2Q) が MM レジスタに触れる。

use crate::ieee::Size;
use crate::inst::mmx::{Mm, MmCount, Mmx};
use crate::inst::sse::Way;
use crate::inst::MemRef;
use crate::state::{Reg, RegBits, RegRef, Width};

use super::sse::{Lanewise, Mandatory, shift_group};
use super::{Cursor, DecodeError, Prefixes, Rm, modrm};

impl Rm {
    /// # 契約
    /// - 後: レジスタなら MM の番号、メモリならそのメモリ
    const fn mm(self) -> Mm {
        match self {
            Rm::Reg(reg) => Mm::Reg(reg),
            Rm::Mem(mem) => Mm::Mem(mem),
        }
    }
}

/// 0x0F の後の番号 `opcode` と欠かせない接頭辞 `prefix` が MM レジスタに触れる命令の番号 (番号の空きを含む) か。
///
/// # 契約
/// - 後: MMX の命令か、MM レジスタに触れる SSE・SSE2 の命令の番号と接頭辞なら `true` @test(mmx_encodings_raise_invalid_opcode_like_the_real_cpu)
///
/// 篩型で絞らない: 番号は全ての値をとる
#[must_use]
#[flux_rs::spec(fn(Mandatory, u8) -> bool)]
pub const fn touches_mm(prefix: Mandatory, opcode: u8) -> bool {
    matches!(
        (prefix, opcode),
        (Mandatory::None | Mandatory::Op, 0x2A | 0x2C | 0x2D)
            | (Mandatory::Rep | Mandatory::Repne, 0xD6)
            | (Mandatory::None, 0x60..=0x77 | 0x7E | 0x7F | 0xC4 | 0xC5 | 0xD0..=0xFE)
    )
}

/// 0x0F の後の番号 `opcode` と欠かせない接頭辞 `prefix` が MM レジスタに触れる命令なら、その命令。
///
/// # 契約
/// - 前: `cur` は接頭辞と 0x0F と番号 `opcode` を読み終えた位置 @caller
/// - 拒む: 続きを読めなければ `u8` と同じ誤り、MMX の番号の空きとレジスタとメモリの形が合わなければ `Invalid`
/// - 後: MM レジスタに触れる命令の番号と接頭辞なら `Some`、他は `None` (何も読まない) @test(mmx_instructions_match_the_cpu) @test(mmx_encodings_raise_invalid_opcode_like_the_real_cpu)
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Option<Mmx>, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn mmx(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Option<Mmx>, DecodeError> {
    if !touches_mm(prefix, opcode) {
        return Ok(None);
    }
    if opcode == EMMS {
        return Ok(Some(Mmx::Empty));
    }
    let (reg, rm) = modrm(cur, prefixes)?;
    let masked = MemRef { seg: prefixes.seg, base: Some(Reg::Edi), index: None, disp: 0, addr: prefixes.addr };
    match operands(cur, prefix, opcode, reg, rm, masked) {
        Ok(op) => Ok(Some(op)),
        Err(error) => Err(error),
    }
}

/// EMMS の番号 (ModRM を持たない)。
pub const EMMS: u8 = 0x77;

/// MM レジスタに触れる番号 `opcode` (EMMS を除く) の、ModRM まで読んだ命令。64 ビットの解読器は、レジスタの番号の下の 3 ビットと
/// 番地 0 のメモリを渡し、本当のオペランドを自分で持つ。
///
/// # 契約
/// - 前: `touches_mm(prefix, opcode)` で、`reg` と `rm` は ModRM の欄、`masked` は MASKMOVQ の書く先 @caller
/// - 拒む: 即値を読めなければ `u8` と同じ誤り、番号の空き (0x6C・0x6D・0xD0・0xD6・0xE6・0xF0、0x71 から 0x73 の reg の欄の空き) とレジスタとメモリの形が合わなければ `Invalid`
/// - 後: 番号の命令 @test(mmx_instructions_match_the_cpu)
/// - 変える: cur.at
/// - 失敗: 変えうる cur.at — 読めた分だけ進む @test(mmx_encodings_raise_invalid_opcode_like_the_real_cpu)
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefix: Mandatory, opcode: u8, reg: RegBits, rm: Rm, masked: MemRef) -> Result<Mmx, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub fn operands(cur: &mut Cursor<'_>, prefix: Mandatory, opcode: u8, reg: RegBits, rm: Rm, masked: MemRef) -> Result<Mmx, DecodeError> {
    let size = if prefix == Mandatory::Op { Size::Double } else { Size::Single };
    match (prefix, opcode) {
        (_, 0x2A) => return Ok(Mmx::FromInts { size, dst: reg, src: rm.mm() }),
        (_, 0x2C | 0x2D) => return Ok(Mmx::ToInts { size, truncate: opcode == 0x2C, dst: reg, src: rm.xmm() }),
        (Mandatory::Rep, _) => return Ok(Mmx::ToXmm { xmm: reg, mm: rm.reg()? }),
        (Mandatory::Repne, _) => return Ok(Mmx::FromXmm { mm: reg, xmm: rm.reg()? }),
        (Mandatory::None | Mandatory::Op, _) => {}
    }
    let src = rm.mm();
    if !matches!(opcode, 0x6C | 0x6D)
        && let Some(kind) = Lanewise::of(opcode)
    {
        return Ok(match kind {
            Lanewise::Int(op, lane) => Mmx::Int { op, lane, dst: reg, src },
            Lanewise::Mix(op) => Mmx::Mix { op, dst: reg, src },
            Lanewise::Bits(op) => Mmx::Bits { op, dst: reg, src },
            Lanewise::Shift(op, lane) => Mmx::Shift { op, lane, dst: reg, count: MmCount::Mm(src) },
        });
    }
    Ok(match opcode {
        0x6E => Mmx::MoveToMm { mm: reg, src: rm.place(Width::W32) },
        0x6F => Mmx::Move { way: Way::Load, mm: reg, other: src },
        0x70 => Mmx::Shuffle { order: cur.u8()?, dst: reg, src },
        0x71..=0x73 => {
            let target = rm.reg()?;
            let count = cur.u8()?;
            let (op, lane) = shift_group(opcode, reg).ok_or(DecodeError::Invalid)?;
            Mmx::Shift { op, lane, dst: target, count: MmCount::Imm(count) }
        }
        0x7E => Mmx::MoveFromMm { dst: rm.place(Width::W32), mm: reg },
        0x7F => Mmx::Move { way: Way::Store, mm: reg, other: src },
        0xC4 => Mmx::InsertWord { dst: reg, src: rm.place(Width::W16), index: cur.u8()? },
        0xC5 => {
            // 即値まで読んでから、メモリの形を #UD とする (iced-x86 と同じく、即値の欠けた列は続きを求める)。
            let index = cur.u8()?;
            Mmx::ExtractWord { dst: RegRef::full(Reg::from_bits(reg)), src: rm.reg()?, index }
        }
        0xD7 => Mmx::MoveMask { dst: RegRef::full(Reg::from_bits(reg)), src: rm.reg()? },
        0xE7 => Mmx::Move { way: Way::Store, mm: reg, other: Mm::Mem(rm.mem()?) },
        0xF7 => {
            let mask = rm.reg()?;
            Mmx::MaskedStore { src: reg, mask, at: masked }
        }
        _ => return Err(DecodeError::Invalid),
    })
}
