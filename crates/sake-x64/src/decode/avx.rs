//! 0x0F の表の VEX の SIMD の命令。

use sake_cpu::decode::Cursor;

use crate::inst::avx::{Avx, Lanewise, Length, Way};
use crate::state::XmmReg;

use super::{DecodeError, Prefixes, modrm};

/// VEX の欄のうち SIMD の命令が使うもの。
#[derive(Clone, Copy)]
pub(super) struct Fields {
    /// 省いた接頭辞: 0 は無し、1 は 0x66、2 は F3、3 は F2。
    pub implied: u8,
    /// VEX.vvvv のレジスタの番号 (書かれた値の否定)。
    pub extra: u8,
    /// 長さ。
    pub length: Length,
}

/// 番号 `opcode` の命令。扱わない SIMD の命令は `Unsupported`。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`、扱わない命令は `Unsupported`、使わない VEX.vvvv が 1111 でなければ `Invalid`
/// - 後: 命令を最後まで読み進め、その作用を返す @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, fields: Fields, opcode: u8) -> Result<Avx, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn avx(cur: &mut Cursor<'_>, prefixes: &Prefixes, fields: Fields, opcode: u8) -> Result<Avx, DecodeError> {
    let Fields { implied, extra, length } = fields;
    // 使わない VEX.vvvv は 1111 でなければ #UD。
    let unused = |op: Avx| if extra == 0 { Ok(op) } else { Err(DecodeError::Invalid) };
    if (opcode, implied) == (0x77, 0) {
        return unused(match length {
            Length::Xmm => Avx::ZeroUpper,
            Length::Ymm => Avx::ZeroAll,
        });
    }
    // (揃った番地だけを許すか, 向き)。
    let moves = match (opcode, implied) {
        (0x10, 0 | 1) | (0x6F, 2) => Some((false, Way::Load)),
        (0x11, 0 | 1) | (0x7F, 2) => Some((false, Way::Store)),
        (0x28, 0 | 1) | (0x6F, 1) => Some((true, Way::Load)),
        (0x29, 0 | 1) | (0x7F, 1) => Some((true, Way::Store)),
        _ => None,
    };
    if let Some((aligned, way)) = moves {
        let modrm = modrm(cur, prefixes)?;
        return unused(Avx::Move { aligned, way, length, reg: XmmReg::from_bits(modrm.reg), other: modrm.xmm_operand() });
    }
    let op = if implied == 1 { Lanewise::of(opcode) } else { None };
    let op = op.ok_or(DecodeError::Unsupported)?;
    let modrm = modrm(cur, prefixes)?;
    Ok(Avx::Lanewise { op, length, dst: XmmReg::from_bits(modrm.reg), first: XmmReg::from_bits(extra), src: modrm.xmm_operand() })
}
