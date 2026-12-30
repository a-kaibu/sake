//! 比べる x87 の命令と値の選び方。

use super::*;

/// 比べる値に寄せた 80 ビットの値。
pub(super) fn value(rng: &mut Rng) -> F80 {
    let sign = if rng.chance() { 0x8000u16 } else { 0 };
    let random = rng.next();
    let (exponent, significand) = match rng.below(16) {
        0 => (0, 0),
        1 => (0, random >> 1 >> rng.below(63)),
        2 => (0, (1 << 63) | (random >> 1)),
        3 => (0x7FFF, 1 << 63),
        4 => (0x7FFF, (3 << 62) | (random >> 2)),
        5 => (0x7FFF, (1 << 63) | ((random >> 2) | 1)),
        6 => (0x7FFF, 0xC000_0000_0000_0000),
        7 => (rng.below(0x7FFF) as u16, random >> 1),
        8 => (0x3FFF + rng.below(64) as u16, (1 << 63) | (random >> rng.below(64))),
        9 => (0x3FFF + rng.below(64) as u16, 1 << 63 | (random & !0xFFFF)),
        10 => (1 + rng.below(80) as u16, (1 << 63) | random),
        11 => (0x7FFE - rng.below(80) as u16, (1 << 63) | random),
        12 => (0x3FFF - rng.below(80) as u16, (1 << 63) | (random & 0xFFFF_FF00_0000_0000)),
        // F64 と F32 の非正規化数でちょうど表せる値。
        13 => (0x3C00 - rng.below(48) as u16, (1 << 63) | (random & 0x7000_0000_0000_0000)),
        14 => (0x3F80 - rng.below(20) as u16, (1 << 63) | (random & 0x7000_0000_0000_0000)),
        _ => (rng.below(0x8000) as u16, (1 << 63) | random),
    };
    F80 { significand, sign_exponent: sign | (exponent & 0x7FFF) }
}

/// 解読でき、参照実行器が扱う x87 の命令。メモリの形は `[ebx + disp8]`。
pub(super) fn instruction(rng: &mut Rng) -> (Vec<u8>, X87) {
    loop {
        let opcode = 0xD8 + rng.below(8) as u8;
        let reg = rng.below(8) as u8;
        let mut bytes = vec![opcode];
        if rng.below(3) == 0 {
            // 環境と状態の出し入れ (D9 /4・/6、DD /4・/6) は 0x66 つきの 16 ビットの形も選ぶ。
            if matches!((opcode, reg), (0xD9 | 0xDD, 4 | 6)) && rng.chance() {
                bytes.insert(0, 0x66);
            }
            bytes.push(0x43 | (reg << 3));
            bytes.push((rng.below(96).cast_signed() - 48) as u8);
        } else {
            bytes.push(0xC0 | (reg << 3) | rng.below(8) as u8);
        }
        match decode(&bytes, CODE) {
            Ok(inst) if usize::from(inst.len) == bytes.len() => {
                if let Op::X87(op) = inst.op {
                    return (bytes, op);
                }
            }
            Ok(_) | Err(DecodeError::Unsupported | DecodeError::Invalid) => {}
            Err(other) => panic!("{bytes:02x?}: {other:?}"),
        }
    }
}

/// D9 の、ModRM が E0 から FF の命令 (ST(0) と ST(1) の演算、定数、超越関数、指数と剰余)。全ての x87 の命令から
/// 選ぶと一つの命令が出る割合は 1/800 ほどで、値の境目を確かめるには少ないので、ここだけを別に選ぶ。
pub(super) fn d9_instruction(rng: &mut Rng) -> (Vec<u8>, X87) {
    loop {
        let bytes = vec![0xD9, 0xE0 + rng.below(0x20) as u8];
        match decode(&bytes, CODE) {
            Ok(inst) => {
                if let Op::X87(op) = inst.op {
                    return (bytes, op);
                }
            }
            Err(DecodeError::Unsupported | DecodeError::Invalid) => {}
            Err(other) => panic!("{bytes:02x?}: {other:?}"),
        }
    }
}

/// 例外の隠し方 (制御語の下位 6 ビット)。`unmask` なら例外ごとに無作為、でなければ全て隠す。
pub(super) fn exception_masks(rng: &mut Rng, unmask: bool) -> u16 {
    if unmask { rng.below(0x40) as u16 } else { 0x3F }
}
