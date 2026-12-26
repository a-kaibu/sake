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
