//! VEX の移動の命令。

use sake_cpu::ieee::Size;

use crate::inst::avx::{Avx, Lane, Way};
use crate::inst::sse::Xmm;
use crate::state::XmmReg;

use super::super::{DecodeError, ModRm, Prefixes};
use super::Fields;

/// 番号 `opcode` の移動の命令。移動でなければ `Unsupported`。
pub(super) fn moves(prefixes: &Prefixes, fields: Fields, opcode: u8, modrm: &ModRm) -> Result<Avx, DecodeError> {
    let (length, reg, other) = (fields.length, XmmReg::from_bits(modrm.reg), modrm.xmm_operand());
    let whole = |aligned, way| fields.unused(Avx::Move { aligned, way, length, reg, other });
    match (opcode, fields.implied) {
        (0x10, 0 | 1) | (0x6F, 2) => whole(false, Way::Load),
        (0x11, 0 | 1) | (0x7F, 2) => whole(false, Way::Store),
        (0x28, 0 | 1) | (0x6F, 1) => whole(true, Way::Load),
        (0x29, 0 | 1) | (0x7F, 1) => whole(true, Way::Store),
        (0x10 | 0x11, 2 | 3) => scalar(fields, opcode, modrm),
        (0x6E, 1) => fields.short(Avx::FromInt { width: fields.wide, dst: reg, src: modrm.place(prefixes, fields.wide) }).and_then(|op| fields.unused(op)),
        (0x7E, 1) => fields.short(Avx::ToInt { width: fields.wide, dst: modrm.place(prefixes, fields.wide), src: reg }).and_then(|op| fields.unused(op)),
        (0x7E, 2) => fields.short(Avx::MoveQuad { way: Way::Load, reg, other }).and_then(|op| fields.unused(op)),
        (0xD6, 1) => fields.short(Avx::MoveQuad { way: Way::Store, reg, other }).and_then(|op| fields.unused(op)),
        (0x50, 0 | 1) | (0xD7, 1) => {
            let lane = match (opcode, fields.implied) {
                (0xD7, _) => Lane::B,
                (_, 0) => Lane::D,
                _ => Lane::Q,
            };
            let Xmm::Reg(src) = other else { return Err(DecodeError::Invalid) };
            fields.unused(Avx::MoveMask { lane, length, dst: modrm.full(), src })
        }
        _ => Err(DecodeError::Unsupported),
    }
}

/// VMOVSS・VMOVSD。VEX.L は見ない。
const fn scalar(fields: Fields, opcode: u8, modrm: &ModRm) -> Result<Avx, DecodeError> {
    let size = if fields.implied == 2 { Size::Single } else { Size::Double };
    let way = if opcode == 0x10 { Way::Load } else { Way::Store };
    let reg = XmmReg::from_bits(modrm.reg);
    match modrm.xmm_operand() {
        Xmm::Mem(mem) => fields.unused(Avx::MoveScalarMemory { size, way, reg, mem }),
        Xmm::Reg(rm) => {
            let (dst, low) = match way {
                Way::Load => (reg, rm),
                Way::Store => (rm, reg),
            };
            Ok(Avx::MoveScalar { size, dst, first: XmmReg::from_bits(fields.extra), low })
        }
    }
}
