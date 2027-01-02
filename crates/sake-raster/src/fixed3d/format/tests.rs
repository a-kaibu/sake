//! 画素の塊を青・緑・赤・アルファに直す計算の性質。

use super::Rows;
use proptest::prelude::*;

use super::Format;
use crate::geom::Rect;

/// DXT1・DXT5・R5G6B5・A4R4G4B4。
const CODES: [u32; 4] = [0x3154_5844, 0x3554_5844, 23, 26];

proptest! {
    #[test]
    fn blocks_unpack_to_their_texels(code in prop::sample::select(CODES.to_vec()), raw in prop::collection::vec(any::<u8>(), 128), left in 0u32..5, top in 0u32..5, width in 0u32..5, height in 0u32..5) {
        let format = Format::of(code).unwrap();
        let (side, bytes) = (format.side(), format.bytes());
        let pitch = 8usize.div_ceil(side).saturating_mul(bytes);
        let part = Rect { left, top, right: left.saturating_add(width).min(8), bottom: top.saturating_add(height).min(8) };
        let mut whole = vec![1; 256];
        format.unpack_into(Rows { bytes: &raw, pitch }, Rect { left: 0, top: 0, right: 8, bottom: 8 }, Rows { bytes: &mut whole, pitch: 32 });
        let mut made = vec![9; 256];
        format.unpack_into(Rows { bytes: &raw, pitch }, part, Rows { bytes: &mut made, pitch: 32 });
        let places = (0..8u32).flat_map(|y| (0..8u32).map(move |x| (x, y)));
        for ((got, full), (x, y)) in made.as_chunks::<4>().0.iter().zip(whole.as_chunks::<4>().0).zip(places) {
            let (column, row) = (usize::try_from(x).unwrap(), usize::try_from(y).unwrap());
            let cell = row.checked_div(side).unwrap().saturating_mul(pitch).saturating_add(column.checked_div(side).unwrap().saturating_mul(bytes));
            let at = row.checked_rem(side).unwrap().saturating_mul(side).saturating_add(column.checked_rem(side).unwrap());
            let texel = raw.get(cell..cell.saturating_add(bytes)).unwrap();
            let [red, green, blue, alpha] = format.real(texel, u32::try_from(at).unwrap(), &[]).map(super::byte);
            prop_assert_eq!(full, &[blue, green, red, alpha]);
            let inside = x >= part.left && x < part.right && y >= part.top && y < part.bottom;
            prop_assert_eq!(got, if inside { full } else { &[9, 9, 9, 9] });
        }
    }
}

proptest! {
    #[test]
    fn a_texel_splits_into_its_block_and_offset(code in prop::sample::select(CODES.to_vec()), at in 0usize..100_000) {
        let format = Format::of(code).unwrap();
        let side = format.side();
        prop_assert_eq!(format.split(at), (at.checked_div(side).unwrap(), at.checked_rem(side).unwrap()));
    }
}

/// 青・緑・赤の順の 8 ビットの形式 (R8G8B8・A8R8G8B8・X8R8G8B8)。
const COLORS: [u32; 3] = [20, 21, 22];

proptest! {
    #[test]
    fn colour_bytes_are_read_and_written_in_place(code in prop::sample::select(COLORS.to_vec()), raw in any::<[u8; 4]>(), color in prop::array::uniform4(-1.0f32..2.0)) {
        let format = Format::of(code).unwrap();
        let bytes = format.bytes();
        let held = raw.get(..bytes).unwrap();
        let [blue, green, red, top] = raw;
        prop_assert_eq!(format.whole(held, &[]), [red, green, blue, if code == 21 { top } else { 255 }]);
        // 書く値は、段ごとに 0 から 1 で止めて 255 を掛けた値に一番近い整数 (ちょうど中ほどは偶数)。
        let mut made = [7u8; 4];
        format.write(color, made.get_mut(..bytes).unwrap());
        let [made_blue, made_green, made_red, made_top] = made;
        let [r, g, b, a] = color;
        let mut written = vec![(made_blue, b), (made_green, g), (made_red, r)];
        if code == 21 {
            written.push((made_top, a));
        } else {
            prop_assert_eq!(made_top, if bytes == 4 { 0 } else { 7 });
        }
        for (byte, value) in written {
            let exact = value.clamp(0.0, 1.0) * 255.0;
            let away = (f32::from(byte) - exact).abs();
            prop_assert!(away < 0.5 || (away.to_bits() == 0.5f32.to_bits() && byte % 2 == 0), "{value} {byte}");
        }
        let cleared = format.cleared(u32::from_le_bytes(raw));
        let all = [blue, green, red, top];
        prop_assert_eq!(cleared.as_slice(), all.get(..bytes).unwrap());
    }
}
