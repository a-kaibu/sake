//! VEX の接頭辞 (C4・C5) を持つ命令: 汎用レジスタの命令 (BMI1・BMI2) はここで、SIMD の命令は [`super::avx`] で読む。

use sake_cpu::decode::Cursor;

use crate::inst::avx::Length;
use crate::inst::{Bmi, Op};
use crate::state::{Reg, Width};

use super::avx::{Fields, avx};
use super::{DecodeError, Prefixes, Rex, modrm};

/// VEX の接頭辞の欄。
struct Vex {
    /// 番号の表: 1 は 0F、2 は 0F38、3 は 0F3A。
    map: u8,
    /// 64 ビットの幅。
    wide: bool,
    /// もう一つのレジスタの番号。
    extra: u8,
    /// ベクトルの長さが 256 ビット。
    long: bool,
    /// 省いた接頭辞: 0 は無し、1 は 0x66、2 は F3、3 は F2。
    implied: u8,
    rex: Rex,
}

/// C4 か C5 の続きを読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], opcode: u8) -> Result<Vex, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn fields(cur: &mut Cursor<'_>, opcode: u8) -> Result<Vex, DecodeError> {
    let first = cur.u8()?;
    let (map, second, x, b) = if opcode == 0xC5 {
        (1, first & 0x7F, 0, 0)
    } else {
        (first & 0x1F, cur.u8()?, (!first & 0x40) >> 3, (!first & 0x20) >> 2)
    };
    let r = (!first & 0x80) >> 4;
    // 2 バイトの形の W は無い (R の位置)。
    let wide = opcode == 0xC4 && second & 0x80 != 0;
    let rex = Rex { present: true, w: wide, r, x, b };
    Ok(Vex { map, wide, extra: (!second >> 3) & 0xF, long: second & 4 != 0, implied: second & 3, rex })
}

/// C4 か C5 で始まる命令。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, opcode: u8) -> Result<Op, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn vex(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8) -> Result<Op, DecodeError> {
    // LOCK・0x66・F2・F3・REX の後の VEX は #UD。
    if prefixes.narrow || prefixes.lock || prefixes.rep != super::Rep::None || prefixes.rex.present {
        return Err(DecodeError::Invalid);
    }
    let vex = fields(cur, opcode)?;
    match vex.map {
        1..=3 => {}
        _ => return Err(DecodeError::Invalid),
    }
    let op = cur.u8()?;
    let inner = Prefixes { rex: vex.rex, ..*prefixes };
    // 汎用レジスタの命令の番号。他は SIMD の命令。
    if !matches!((vex.map, op), (2, 0xF2 | 0xF3 | 0xF5 | 0xF6 | 0xF7) | (3, 0xF0)) {
        if vex.map != 1 {
            return Err(DecodeError::Unsupported);
        }
        let length = if vex.long { Length::Ymm } else { Length::Xmm };
        return Ok(Op::Avx(avx(cur, &inner, Fields { implied: vex.implied, extra: vex.extra, length, wide: if vex.wide { Width::W64 } else { Width::W32 } }, op)?));
    }
    if vex.long {
        return Err(DecodeError::Invalid);
    }
    let modrm = modrm(cur, &inner)?;
    let width = if vex.wide { Width::W64 } else { Width::W32 };
    let extra = Reg::from_bits(vex.extra);
    let mut dst = modrm.full();
    let kind = match (vex.map, op, vex.implied) {
        (2, 0xF2, 0) => Bmi::Andn { first: extra },
        (2, 0xF3, 0) => {
            dst = extra;
            match modrm.field {
                1 => Bmi::Blsr,
                2 => Bmi::Blsmsk,
                3 => Bmi::Blsi,
                _ => return Err(DecodeError::Invalid),
            }
        }
        (2, 0xF5, 0) => Bmi::Bzhi { index: extra },
        (2, 0xF5, 2) => Bmi::Pext { value: extra },
        (2, 0xF5, 3) => Bmi::Pdep { value: extra },
        (2, 0xF6, 3) => Bmi::Mulx { low: extra },
        (2, 0xF7, 0) => Bmi::Bextr { control: extra },
        (2, 0xF7, 1) => Bmi::Shlx { count: extra },
        (2, 0xF7, 2) => Bmi::Sarx { count: extra },
        (2, 0xF7, 3) => Bmi::Shrx { count: extra },
        (3, 0xF0, 3) => {
            if vex.extra != 0 {
                return Err(DecodeError::Invalid);
            }
            Bmi::Rorx { count: cur.u8()? }
        }
        _ => return Err(DecodeError::Invalid),
    };
    Ok(Op::Bits(kind, width, dst, modrm.place(&inner, width)))
}
