use crate::texture::Kind;
use proptest::prelude::*;

use super::{Bitmap, Place, decode, decode_level, decode_place, loaded_info, power_of_two};
use crate::image::{FileFormat, Info, info};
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
fn unmeasured_bitmaps_are_refused() {
    assert_eq!(read(&file(32, 3, 2)), None);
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
        proptest::prop_assert_eq!(found.and_then(|info| decode_place(&data, info, Place { face: level, level }).ok()), read(&data));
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

proptest::proptest! {
    /// 8 ビットの画像は、索引の指すパレットの色を上の行から並べ、色の無い番号は白。見出し (BITMAPFILEHEADER) を外した DIB も同じ画素。
    #[test]
    fn paletted_bitmaps_and_bare_dibs_read_the_palette(
        (width, height, used) in (1u32..9, 1u32..5, 0u32..5),
        palette in proptest::collection::vec(proptest::prelude::any::<[u8; 4]>(), 256),
        indices in proptest::collection::vec(proptest::prelude::any::<u8>(), 32),
    ) {
        let colors = if used == 0 { 256 } else { used };
        let count = usize::try_from(colors).expect("収まる");
        let stride = usize::try_from(width).expect("収まる").next_multiple_of(4);
        let entries: Vec<u8> = palette.iter().take(count).flatten().copied().collect();
        let pixels: Vec<u8> = indices.iter().copied().cycle().take(stride.saturating_mul(usize::try_from(height).expect("収まる"))).collect();
        let offset = 54usize.saturating_add(entries.len());
        let mut data = vec![b'B', b'M'];
        for word in [u32::try_from(offset.saturating_add(pixels.len())).expect("収まる"), 0, u32::try_from(offset).expect("収まる"), 40, width, height] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        data.extend_from_slice(&[1, 0, 8, 0]);
        for word in [0u32, 0, 0, 0, used, 0] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        data.extend_from_slice(&entries);
        data.extend_from_slice(&pixels);
        let found = read(&data);
        proptest::prop_assert_eq!(&found, &read(data.split_at(14).1));
        let row = usize::try_from(width).expect("収まる");
        let expected: Vec<u8> = pixels
            .chunks_exact(stride)
            .rev()
            .flat_map(|line| line.iter().take(row))
            .flat_map(|&index| {
                let entry = usize::from(index);
                let [blue, green, red, _] = if entry < count { palette.get(entry).copied().expect("色が在る") } else { [u8::MAX; 4] };
                [blue, green, red, 0]
            })
            .collect();
        proptest::prop_assert_eq!(found.map(|bitmap| (bitmap.format, bitmap.bytes)), Some((Format::X8R8G8B8, expected)));
    }
}

proptest::proptest! {
    /// 画素が X1R5G5B5 の TGA だけ、情報の形式を X1R5G5B5 にする。
    #[test]
    fn a_tga_without_alpha_bits_is_shown_as_x1r5g5b5(tga in proptest::prelude::any::<bool>(), bare in proptest::prelude::any::<bool>()) {
        let file = if tga { FileFormat::Tga } else { FileFormat::Bmp };
        let found = Info { width: 1, height: 1, depth: 1, mips: 1, format: Format::A1R5G5B5.code(), resource: Kind::Flat, file };
        let format = if bare { Format::X1R5G5B5 } else { Format::A1R5G5B5 };
        let picture = Bitmap { format, bytes: vec![0, 0], indexed: None, blocks: None };
        let shown = loaded_info(found, &picture);
        proptest::prop_assert_eq!(shown.format, if tga && bare { Format::X1R5G5B5.code() } else { found.format });
        proptest::prop_assert_eq!(Info { format: found.format, ..shown }, found);
    }
}
