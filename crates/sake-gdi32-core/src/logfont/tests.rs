use proptest::prelude::*;

use super::*;

proptest! {
    /// before_nul は最初の NUL の前の全部。
    #[test]
    fn names_end_at_the_first_nul(units in proptest::collection::vec(0u8..3, 0..40)) {
        let name = before_nul(&units);
        prop_assert!(!name.contains(&0));
        prop_assert!(units.starts_with(name));
        prop_assert!(name.len() == units.len() || units.get(name.len()) == Some(&0));
    }

    /// named のフォントは高さ、太さ、文字集合、品質、名前を返し、set_pitch_and_family は lfPitchAndFamily だけを替える。
    #[test]
    fn named_fonts_keep_their_fields(height in any::<i32>(), weight in any::<u32>(), charset in any::<u8>(), quality in any::<u8>(), family in any::<u8>()) {
        let mut font = Font::named(Plain { height, weight, charset, quality, face: [0; FACE_LEN] });
        font.set_pitch_and_family(family);
        let bytes = [height.to_le_bytes(), [0; 4], [0; 4], [0; 4], weight.to_le_bytes(), [0, 0, 0, charset], [0, 0, quality, family]];
        prop_assert_eq!(*font.header(), bytes.map(u32::from_le_bytes));
        prop_assert!(font.name().is_empty());
        prop_assert!(font.written().is_none());
    }

    /// LOGFONTA は from_logfont と logfont の往復で、名前の NUL の前と 7 語を保つ。
    #[test]
    fn logfonta_round_trips(words in any::<[u32; 7]>(), name in proptest::collection::vec(1u8.., 0..FACE_LEN)) {
        let mut bytes = [0u8; 60];
        for (slot, byte) in bytes.iter_mut().zip(words.into_iter().flat_map(u32::to_le_bytes).chain(name.iter().copied())) {
            *slot = byte;
        }
        let font = Font::from_logfont(&bytes);
        prop_assert_eq!(*font.header(), words);
        prop_assert_eq!(font.name(), name.as_slice());
        let again = font.logfont();
        prop_assert_eq!(again.get(..HEADER_LEN), bytes.get(..HEADER_LEN));
    }

    /// 高さ、太さ、飾り、向き、文字集合、名前の長さの問いは、それぞれの欄だけを読む。
    #[test]
    fn queries_read_their_fields(words in any::<[u32; 7]>(), id in any::<u32>()) {
        let mut bytes = [0u8; 60];
        for (slot, byte) in bytes.iter_mut().zip(words.into_iter().flat_map(u32::to_le_bytes)) {
            *slot = byte;
        }
        let mut font = Font::from_logfont(&bytes);
        let [height, width, escapement, orientation, weight, style, _] = words;
        let [italic, underline, strike_out, charset] = style.to_le_bytes();
        let height = height.cast_signed();
        prop_assert_eq!(font.effective_height(), if height == 0 { -18 } else { height });
        prop_assert_eq!(font.width(), width.cast_signed());
        prop_assert_eq!(font.weight(), weight);
        prop_assert_eq!(font.is_bold(), weight >= 700);
        prop_assert_eq!(font.is_italic(), italic != 0);
        prop_assert_eq!(font.is_decorated(), underline != 0 || strike_out != 0);
        prop_assert_eq!(font.is_turned(), escapement != 0 || orientation != 0);
        prop_assert_eq!(font.charset(), charset);
        prop_assert_eq!(font.face_len(), font.name().len().saturating_add(1).min(FACE_LEN));
        prop_assert_eq!(font.is_shiftjis(), charset == 0x80);
        prop_assert_eq!(font.bound_memfont_id(), None);
        font.bound = Bound::Memory(id);
        prop_assert_eq!(font.bound_memfont_id(), Some(id));
    }
}
