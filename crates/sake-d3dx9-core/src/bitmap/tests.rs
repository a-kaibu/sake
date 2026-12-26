use proptest::prelude::*;

use super::{Bitmap, decode, decode_level, power_of_two};
use crate::image::info;
use crate::load::Format;

/// `bits` の 2x2 の BMP。画素は下の行の左から 1, 2, 3, ...
fn file(bits: u8, compression: u8, height: i32) -> Vec<u8> {
    let step = usize::from(bits) / 8;
    let stride = if step == 3 { 8 } else { step.saturating_mul(2) };
    let mut data = vec![b'B', b'M'];
    let size = u32::try_from(stride.saturating_mul(2).saturating_add(54)).unwrap_or(0);
    for word in [size, 0, 54, 40, 2] {
        data.extend_from_slice(&word.to_le_bytes());
    }
    data.extend_from_slice(&height.to_le_bytes());
    data.extend_from_slice(&[1, 0, bits, 0, compression, 0, 0, 0]);
    data.resize(54, 0);
    let mut value = 0u8;
    for _ in 0..2 {
        let mut row = Vec::new();
        for _ in 0..step.saturating_mul(2) {
            value = value.wrapping_add(1);
            row.push(value);
        }
        row.resize(stride, 0);
        data.extend(row);
    }
    data
}

fn read(data: &[u8]) -> Option<Bitmap> {
    decode(data, info(data)?).ok()
}

#[test]
fn rows_come_out_top_down() {
    let colors = read(&file(32, 0, 2));
    assert_eq!(colors, Some(Bitmap { format: Format::A8R8G8B8, bytes: (9..17).chain(1..9).collect(), indexed: None, blocks: None }));
    let opaque = read(&file(24, 0, 2));
    assert_eq!(opaque, Some(Bitmap { format: Format::X8R8G8B8, bytes: vec![7, 8, 9, 0, 10, 11, 12, 0, 1, 2, 3, 0, 4, 5, 6, 0], indexed: None, blocks: None }));
}

#[test]
fn only_plain_bottom_up_bitmaps_are_read() {
    assert_eq!(read(&file(16, 0, 2)), None);
    assert_eq!(read(&file(32, 3, 2)), None);
    assert_eq!(read(&file(32, 0, -2)), None);
    let whole = file(32, 0, 2);
    let found = info(&whole);
    assert_eq!(whole.get(..whole.len() - 1).zip(found).and_then(|(cut, found)| decode(cut, found).ok()), None);
}

#[test]
fn powers_of_two_round_up() {
    assert_eq!(power_of_two(0), Some(1));
    assert_eq!(power_of_two(3), Some(4));
    assert_eq!(power_of_two(4), Some(4));
    assert_eq!(power_of_two(u32::MAX), None);
}

proptest::proptest! {
    #[test]
    fn only_dds_has_lower_levels(level in proptest::prelude::any::<u32>()) {
        let data = file(32, 0, 2);
        let found = info(&data);
        proptest::prop_assert_eq!(found.and_then(|info| decode_level(&data, info, level).ok()), read(&data));
    }
}

proptest! {
    #![proptest_config(crate::samples::config())]

    /// 直した辺は 2 の冪で、元の辺より小さくなく、半分にすると足りない。
    #[test]
    fn sides_round_up_to_the_nearest_power(shift in 0u32..32, side in any::<u32>()) {
        let side = side >> shift;
        match power_of_two(side) {
            Some(power) => prop_assert!(power.is_power_of_two() && power >= side && (power == 1 || power >> 1 < side)),
            None => prop_assert!(side > 0x8000_0000),
        }
    }
}
