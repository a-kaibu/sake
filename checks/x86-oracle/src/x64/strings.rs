//! SSE4.2 の文字列の比較の場合を作る。乱数の値では一致も終端もほぼ起きないので、少ない種類の値を並べる。

use super::*;

/// PCMPESTRM・PCMPESTRI・PCMPISTRM・PCMPISTRI だけのバイト列。
pub(super) fn bytes(rng: &mut Rng) -> [u8; 15] {
    let mut head: Vec<u8> = vec![0x66];
    if rng.0.chance() {
        head.push(0x40 | rng.below(16) as u8);
    }
    head.extend([0x0F, 0x3A, rng.pick(&[0x60, 0x61, 0x62, 0x63])]);
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.0.byte());
    bytes[..head.len()].copy_from_slice(&head);
    bytes
}

/// 少ない種類の値を並べた 128 ビット (0 は終端、0x80 と 0xFF は符号つきで負)。
pub(super) fn text(rng: &mut Rng) -> u128 {
    u128::from_le_bytes(std::array::from_fn(|_| rng.pick(&[0, 1, b'a', b'b', b'c', b'z', 0x7F, 0x80, 0xFF, b'a', b'b'])))
}

/// 明示の長さ: 欄の数の前後の正と負の値。時々、下の 32 ビットだけが小さい値。
pub(super) fn length(rng: &mut Rng) -> u64 {
    let small = rng.below(40).wrapping_sub(20);
    if rng.below(8) == 0 { small ^ (1 << 32) } else { small }
}
