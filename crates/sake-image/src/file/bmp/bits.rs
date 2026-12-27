//! 画素のビットの並びと形式。

use super::*;

/// 1 画素のビット数が同じ形式 (行の幅を数えるため)。
///
/// # 契約
/// - 後: ビット数が `bits` の形式 ([`format`] の受けるビット数だけを渡す) @test(bitmaps_match_the_measured_rules)
pub(super) const fn format_of_bits(bits: u16) -> Format {
    match bits {
        1 => Format::Index(Depth::One),
        4 => Format::Index(Depth::Four),
        8 => Format::Index(Depth::Eight),
        16 => Format::Bgr555,
        24 => Format::Bgr24,
        _ => Format::Bgr32,
    }
}

/// 答える形式と、画素ごとに読み替えるビットの欄。
///
/// # 契約
/// - 拒む: 測っていないビット数と欄の組は `None`
/// - 後: 決まった並びの欄はその形式で画素をそのまま、ほかの欄は Bgr32 @test(bitmaps_match_the_measured_rules)
pub(super) const fn format(bits: u16, fields: Option<Fields>) -> Option<(Format, Option<Fields>)> {
    let Some(fields) = fields else {
        return match bits {
            1 | 4 | 8 | 16 | 24 | 32 => Some((format_of_bits(bits), None)),
            _ => None,
        };
    };
    let known = match (bits, fields) {
        (16, [0x7c00, 0x03e0, 0x001f, 0]) => Format::Bgr555,
        (16, [0xf800, 0x07e0, 0x001f, 0]) => Format::Bgr565,
        (32, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0]) => Format::Bgr32,
        (32, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000]) => Format::Bgra32,
        (16 | 32, fields) => return Some((Format::Bgr32, Some(fields))),
        _ => return None,
    };
    Some((known, None))
}

/// 一行の画素の欄を 8 ビットずつに広げる。
///
/// # 契約
/// - 後: 青・緑・赤・0 の並び。`row` バイトで止める @test(bitmaps_match_the_measured_rules)
pub(super) fn spread(line: &[u8], bits: u16, [red, green, blue, _]: Fields, row: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(row);
    let (step, high) = if bits == 16 { (2, false) } else { (4, true) };
    for pixel in line.chunks_exact(step) {
        let value = match *pixel {
            [a, b, c, d] if high => u32::from_le_bytes([a, b, c, d]),
            [a, b] => u32::from(u16::from_le_bytes([a, b])),
            _ => 0,
        };
        if out.len() < row {
            out.extend_from_slice(&[field(value, blue), field(value, green), field(value, red), 0]);
        }
    }
    out
}

/// `mask` のビットの値を 8 ビットにする。
///
/// # 契約
/// - 後: 8 ビットより狭ければビットを繰り返し、広ければ上の 8 ビット。欄が無ければ 0 @kani(bit_fields_repeat_to_eight_bits)
pub(crate) const fn field(value: u32, mask: u32) -> u8 {
    let width = mask.count_ones();
    // 左に詰めた値。狭い欄は、詰めた値を自分の幅だけ右へずらして重ねる。
    let mut filled = (value & mask).wrapping_shl(mask.leading_zeros());
    if width == 0 {
        return 0;
    }
    let mut have = width;
    while have < 8 {
        filled |= filled.wrapping_shr(have);
        have = have.wrapping_mul(2);
    }
    let [_, _, _, top] = filled.to_le_bytes();
    top
}
