//! VEX の SIMD の命令の場合を作る。無作為なバイトでは接頭辞の欄が合うことがほとんど無い。

use super::*;

/// VEX の 2 バイトか 3 バイトの接頭辞に、0x0F の表の番号を続けたバイト列。
pub(super) fn bytes(rng: &mut Rng) -> [u8; 15] {
    let mut head = Vec::new();
    // セグメントと番地の幅の接頭辞は VEX の前に置ける。
    if rng.below(16) == 0 {
        head.push(rng.pick(&[0x2E, 0x36, 0x3E, 0x26, 0x64, 0x65, 0x67]));
    }
    // R・X・B、vvvv、L、pp。vvvv を使わない命令のために、半分は 1111 にする。
    let extended = rng.0.byte() & 0x80;
    let vvvv = if rng.0.chance() { 0x78 } else { rng.0.byte() & 0x78 };
    let rest = vvvv | rng.0.byte() & 0x07;
    if rng.0.chance() {
        head.extend([0xC5, extended | rest]);
    } else {
        head.extend([0xC4, rng.0.byte() & 0xE0 | 1, rng.0.byte() & 0x80 | rest]);
    }
    let moves = [0x10, 0x11, 0x28, 0x29, 0x6E, 0x6F, 0x70, 0x71, 0x72, 0x73, 0x77, 0x7E, 0x7F, 0xD6, 0xD7];
    let opcode = match rng.below(4) {
        0 => rng.pick(&moves),
        1 => 0x60 + (rng.0.byte() & 0x1F),
        // 浮動小数点の混ぜ・印・演算。
        2 => 0x50 | (rng.0.byte() & 0x0F) ^ if rng.below(4) == 0 { 0x40 } else { 0 },
        _ => 0xD0 | (rng.0.byte() & 0x2F),
    };
    head.push(opcode);
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.0.byte());
    bytes[..head.len()].copy_from_slice(&head);
    bytes
}
