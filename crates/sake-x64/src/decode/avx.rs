//! 0x0F の表の VEX の SIMD の命令。

mod moves;

use sake_cpu::decode::Cursor;
use sake_cpu::decode::sse::ShiftGroup;

use crate::inst::avx::{Avx, Float, Lanes, Lanewise, Length, Shuffle};
use crate::inst::sse::Xmm;
use crate::state::{Width, XmmReg};

use super::{DecodeError, ModRm, Prefixes, modrm};

/// VEX の欄のうち SIMD の命令が使うもの。
#[derive(Clone, Copy)]
pub(super) struct Fields {
    /// 省いた接頭辞: 0 は無し、1 は 0x66、2 は F3、3 は F2。
    pub implied: u8,
    /// VEX.vvvv のレジスタの番号 (書かれた値の否定)。
    pub extra: u8,
    /// 長さ。
    pub length: Length,
    /// VEX.W。
    pub wide: Width,
}

impl Fields {
    /// vvvv を使わない命令 `op`。1111 でなければ #UD。
    const fn unused(self, op: Avx) -> Result<Avx, DecodeError> {
        if self.extra == 0 { Ok(op) } else { Err(DecodeError::Invalid) }
    }

    /// 128 ビットの形だけの命令 `op`。
    const fn short(self, op: Avx) -> Result<Avx, DecodeError> {
        if matches!(self.length, Length::Xmm) { Ok(op) } else { Err(DecodeError::Invalid) }
    }

    /// 浮動小数点の欄の並び (無しは PS、0x66 は PD、F3 は SS、F2 は SD)。
    const fn lanes(self) -> Lanes {
        match self.implied {
            0 => Lanes::Ps,
            1 => Lanes::Pd,
            2 => Lanes::Ss,
            _ => Lanes::Sd,
        }
    }
}

/// 番号 `opcode` の命令。扱わない SIMD の命令は `Unsupported`。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`、扱わない命令は `Unsupported`、使わない VEX.vvvv が 1111 でない・許さない長さは `Invalid`
/// - 後: 命令を最後まで読み進め、その作用を返す @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, fields: Fields, opcode: u8) -> Result<Avx, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn avx(cur: &mut Cursor<'_>, prefixes: &Prefixes, fields: Fields, opcode: u8) -> Result<Avx, DecodeError> {
    if (opcode, fields.implied) == (0x77, 0) {
        return fields.unused(match fields.length {
            Length::Xmm => Avx::ZeroUpper,
            Length::Ymm => Avx::ZeroAll,
        });
    }
    let packed = fields.implied < 2;
    let lanewise = match (opcode, fields.implied) {
        // 浮動小数点の欄の混ぜとビットの演算は、整数の演算と同じ。
        (0x14, 0 | 1) => Lanewise::of(if fields.implied == 1 { 0x6C } else { 0x62 }),
        (0x15, 0 | 1) => Lanewise::of(if fields.implied == 1 { 0x6D } else { 0x6A }),
        (0x54, 0 | 1) => Lanewise::of(0xDB),
        (0x55, 0 | 1) => Lanewise::of(0xDF),
        (0x56, 0 | 1) => Lanewise::of(0xEB),
        (0x57, 0 | 1) => Lanewise::of(0xEF),
        (_, 1) => Lanewise::of(opcode),
        _ => None,
    };
    if let Some(op) = lanewise {
        let modrm = modrm(cur, prefixes)?;
        return Ok(Avx::Lanewise { op, length: fields.length, dst: XmmReg::from_bits(modrm.reg), first: XmmReg::from_bits(fields.extra), src: modrm.xmm_operand() });
    }
    let float = match opcode {
        0x51 => Some(Float::Sqrt),
        0x52 if fields.implied == 0 || fields.implied == 2 => Some(Float::Rsqrt),
        0x53 if fields.implied == 0 || fields.implied == 2 => Some(Float::Rcp),
        0x58 => Some(Float::Add),
        0x59 => Some(Float::Mul),
        0x5C => Some(Float::Sub),
        0x5D => Some(Float::Min),
        0x5E => Some(Float::Div),
        0x5F => Some(Float::Max),
        _ => None,
    };
    if let Some(op) = float {
        let modrm = modrm(cur, prefixes)?;
        // スカラーの形は VEX.L を見ない。
        let length = if packed { fields.length } else { Length::Xmm };
        let op_is_unary = matches!(op, Float::Sqrt | Float::Rsqrt | Float::Rcp);
        let result = Avx::Float { op, lanes: fields.lanes(), length, dst: XmmReg::from_bits(modrm.reg), first: XmmReg::from_bits(fields.extra), src: modrm.xmm_operand() };
        return if op_is_unary && packed { fields.unused(result) } else { Ok(result) };
    }
    let modrm = modrm(cur, prefixes)?;
    other(cur, prefixes, fields, opcode, &modrm)
}

/// ModRM の後に即値を持つ並べ替え・シフトと、移動。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, fields: Fields, opcode: u8, modrm: &ModRm) -> Result<Avx, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn other(cur: &mut Cursor<'_>, prefixes: &Prefixes, fields: Fields, opcode: u8, modrm: &ModRm) -> Result<Avx, DecodeError> {
    let length = fields.length;
    let dst = XmmReg::from_bits(modrm.reg);
    match (opcode, fields.implied) {
        (0x70, 1..=3) => {
            let kind = match fields.implied {
                1 => Shuffle::Dwords,
                2 => Shuffle::HighWords,
                _ => Shuffle::LowWords,
            };
            let src = modrm.xmm_operand();
            fields.unused(Avx::Shuffle { kind, order: cur.u8()?, length, dst, src })
        }
        (0x71..=0x73, 1) => {
            let Xmm::Reg(src) = modrm.xmm_operand() else { return Err(DecodeError::Invalid) };
            let count = cur.u8()?;
            let dst = XmmReg::from_bits(fields.extra);
            if let (0x73, 3 | 7) = (opcode, modrm.field) {
                return Ok(Avx::ShiftBytes { left: modrm.field == 7, length, dst, src, count });
            }
            let (op, lane) = ShiftGroup { opcode, field: modrm.field }.shift().ok_or(DecodeError::Unsupported)?;
            Ok(Avx::ShiftImmediate { op, lane, length, dst, src, count })
        }
        _ => moves::moves(prefixes, fields, opcode, modrm),
    }
}
