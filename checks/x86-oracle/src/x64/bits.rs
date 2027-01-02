//! ビットを扱う命令 (POPCNT・TZCNT・LZCNT と、VEX の BMI1・BMI2) の場合を作る。

use super::*;

/// ビットを扱う命令だけのバイト列。時々、#UD になる接頭辞や欄にする。
pub(super) fn bytes(rng: &mut Rng) -> [u8; 15] {
    let mut head: Vec<u8> = Vec::new();
    head.extend(rng.pick(&[None, None, None, Some(0x64), Some(0x65), Some(0x67)]));
    if rng.below(4) == 0 {
        head.extend(rng.pick(&[None, Some(0x66)]));
        head.push(0xF3);
        head.extend(rng.pick(&[None, Some(0x41), Some(0x48), Some(0x4D)]));
        head.extend([0x0F, rng.pick(&[0xB8, 0xBC, 0xBD])]);
    } else {
        // VEX の前の 0x66・F2・F3・LOCK・REX は #UD。
        if rng.below(16) == 0 {
            head.push(rng.pick(&[0x66, 0xF2, 0xF3, 0xF0, 0x48]));
        }
        let map = rng.pick(&[2u8, 2, 2, 2, 3]);
        let (opcode, implied) = if map == 3 { (0xF0, 3) } else { (rng.pick(&[0xF2, 0xF3, 0xF5, 0xF6, 0xF7]), rng.below(4) as u8) };
        // 反転した R・X・B と表の番号。
        head.extend([0xC4, (rng.below(8) as u8) << 5 | map]);
        // W、反転した vvvv、L、省いた接頭辞。RORX の vvvv は 1111 でなければ #UD。
        let extra = if map == 3 && rng.below(4) != 0 { 0xF } else { rng.below(16) as u8 };
        let long = u8::from(rng.below(16) == 0);
        head.extend([(rng.below(2) as u8) << 7 | extra << 3 | long << 2 | implied, opcode]);
    }
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.0.byte());
    bytes[..head.len()].copy_from_slice(&head);
    bytes
}
