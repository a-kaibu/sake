//! ImageList_Write が書くバイトと、書く順。

use proptest::prelude::*;
use sake_gdi32_core::packed::{self, Header, Pixels};
use sake_gdi32_core::strip::Grain;

use super::{Dib, dib, head};
use crate::imagelist::world::listed;
use crate::pixels::stored_flags;
use crate::stream::{Head, Kind, Opening, opening};

proptest! {
    /// 書いた帯は、DIB を読む側で読むと元の画素になる (24 ビット)。
    #[test]
    fn a_written_strip_decodes_back(width in 1..9_u32, height in 1..6_u32, seed: u32) {
        let pixels: Vec<u32> = (0..width.saturating_mul(height)).map(|at| seed.wrapping_mul(at.wrapping_add(1)) & 0x00FF_FFFF).collect();
        let [file, info, bits] = dib(Dib { size: (width, height), depth: 24, palette: Vec::new(), pixels: pixels.clone() });
        prop_assert_eq!(file.len(), 14);
        let Header::Layout(layout) = packed::header_of(&info) else { return Err(TestCaseError::fail("見出し")) };
        let whole = [info.as_slice(), &bits].concat();
        let Some(Pixels { colors, .. }) = packed::decode(&layout, &whole) else { return Err(TestCaseError::fail("画素")) };
        let read: Vec<u32> = colors.iter().map(|color| u32::from_le_bytes([color.blue, color.green, color.red, 0])).collect();
        prop_assert_eq!(read, pixels);
    }

    /// 見出しは、ImageList_Read の読み方で同じ数と大きさに読める。
    #[test]
    fn a_written_head_reads_back(count in 1..100_u32, background: u32) {
        let mut list = listed(count, Grain::Screen, true);
        list.background = background;
        let Opening::Head(Head { count: read, size, background: back, kind, capacity, .. }) = opening(&head(&list, 0x10FF)) else { return Err(TestCaseError::fail("見出し")) };
        prop_assert_eq!((read, size, back, kind), (count, list.size, background, Kind::Device));
        prop_assert_eq!(capacity, list.capacity.saturating_add(1));
    }
}

proptest! {
    /// 作った並びが覚える印は、色の形を指さなければ 4 ビットになり、他は与えた印のまま。
    #[test]
    fn stored_flags_name_a_colour_form(flags: u32) {
        let stored = stored_flags(flags);
        prop_assert_ne!(stored & 0xFE, 0);
        prop_assert_eq!(stored, if flags & 0xFE == 0 { flags | 4 } else { flags });
    }
}
