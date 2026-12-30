//! 比べる MMX の命令と値の選び方。

use super::*;

/// 欄ごとに境界の値 (0・全て 1・符号の境・小さな値) を混ぜた 64 ビットの値。
pub(super) fn lanes_value(rng: &mut Rng) -> u64 {
    let width = rng.pick(&[8u32, 16, 32, 64]);
    let mut value = 0u64;
    for lane in 0..(64 / width) {
        let mask = if width == 64 { u64::MAX } else { (1u64 << width) - 1 };
        let top = 1u64 << (width - 1);
        let bits = match rng.below(6) {
            0 => 0,
            1 => mask,
            2 => top,
            3 => top - 1,
            4 => rng.below(4).into(),
            _ => rng.next() & mask,
        };
        value |= bits << (lane * width);
    }
    value
}

/// x87 のレジスタの値: MM の値として書いた形 (符号と指数が全て 1) か、浮動小数点数の形。
pub(super) fn register(rng: &mut Rng) -> F80 {
    let significand = lanes_value(rng);
    let sign_exponent = match rng.below(4) {
        0 => 0xFFFF,
        1 => 0x3FFF,
        2 => 0,
        _ => rng.next() as u16,
    };
    F80 { significand, sign_exponent }
}

/// 単精度・倍精度の値か、整数の欄の値を混ぜた XMM の値。
pub(super) fn xmm_value(rng: &mut Rng) -> u128 {
    let lane = |rng: &mut Rng| -> u64 {
        match rng.below(4) {
            0 => u64::from(rng.pick(&[0x3F80_0000u32, 0x4F00_0000, 0xCF00_0001, 0x7FC0_0000, 0x0000_0001, 0x3F00_0000])) | u64::from(rng.pick(&[0x4EFF_FFFFu32, 0xC000_0000, 0x7F80_0000, 0x3FC0_0000])) << 32,
            1 => rng.pick(&[0x41DF_FFFF_FFC0_0000u64, 0xC1E0_0000_0020_0000, 0x3FE0_0000_0000_0000, 0x7FF8_0000_0000_0000, 0x4000_0000_0000_0001]),
            _ => lanes_value(rng),
        }
    };
    u128::from(lane(rng)) | u128::from(lane(rng)) << 64
}

/// 解読でき、参照実行器が扱う MMX の命令。メモリの形は `[ebx + disp8]` (半分は 16 の倍数)。
pub(super) fn instruction(rng: &mut Rng) -> (Vec<u8>, Mmx) {
    loop {
        let opcode = rng.pick(&[0x2Au8, 0x2C, 0x2D, 0xD6, 0x77, 0x6E, 0x6F, 0x7E, 0x7F, 0x70, 0x71, 0x72, 0x73, 0xC4, 0xC5, 0xD7, 0xE7, 0xF7]);
        let opcode = if rng.chance() { opcode } else { rng.pick(&[0x60u8, 0xD0, 0xE0, 0xF0]) + rng.below(16) as u8 };
        let mut bytes = match rng.below(8) {
            0 => vec![0x66],
            1 => vec![0xF3],
            2 => vec![0xF2],
            _ => Vec::new(),
        };
        bytes.push(0x0F);
        bytes.push(opcode);
        simd_operand(rng, &mut bytes);
        bytes.push(rng.byte());
        let Ok(inst) = decode(&bytes, CODE) else { continue };
        let Op::Mmx(op) = inst.op else { continue };
        let written = match op {
            Mmx::MoveFromMm { dst: Place::Reg(dst), .. } | Mmx::MoveMask { dst, .. } | Mmx::ExtractWord { dst, .. } => Some(dst.reg),
            _ => None,
        };
        if !keeps_harness_registers(written, &format!("{op:?}")) {
            continue;
        }
        bytes.truncate(usize::from(inst.len));
        return (bytes, op);
    }
}
