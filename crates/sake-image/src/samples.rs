//! 試験の絵: kikizake の Windows の記録と同じ画素とパレット。

use crate::palette::Palette;

/// kikizake の xorshift32 の画素。
pub(crate) fn noise(seed: u32, count: usize) -> Vec<u8> {
    let mut state = seed;
    (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

/// kikizake の 16 色のパレット。5 番だけ透明度が 0x40。
pub(crate) fn palette() -> Palette {
    let color = |i: u8| {
        let byte = |step: u8| i.wrapping_mul(step);
        u32::from_le_bytes([byte(71), !byte(13), byte(17), if i == 5 { 0x40 } else { 0xff }])
    };
    Palette::custom((0..16).map(color).collect()).unwrap()
}
