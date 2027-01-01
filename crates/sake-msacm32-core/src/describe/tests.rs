//! 説明の文字と行の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use sake_winapi::word::Word;

use super::driver::{Head, converted as described, details, size as driver_size};
use super::tag::{Asked, Query, anywhere, bytes, converted as tagged, of, size as tag_size};
use super::{Fields, narrowed, text};
use crate::builtin::every;

fn kind() -> impl Strategy<Value = Encoding> {
    prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]
}

fn page() -> impl Strategy<Value = CodePage> {
    prop_oneof![Just(CodePage::Western), Just(CodePage::Japanese)]
}

fn width(kind: Encoding) -> usize {
    match kind {
        Encoding::Ansi => 1,
        Encoding::Wide => 2,
    }
}

proptest! {
    #[test]
    fn prop_the_texts_fill_their_rooms(name in "[ -~]{0,20}", kind in kind(), code_page in page(), room in 24_usize..64) {
        let out = text(code_page, name.as_bytes(), kind, room).unwrap();
        prop_assert_eq!(out.len(), room.saturating_mul(width(kind)));
        let mut wide: Vec<u8> = vec![7, 0, 0, 0];
        for unit in name.encode_utf16().chain(std::iter::repeat_n(0, room.saturating_sub(name.len()))) {
            wide.extend(unit.to_le_bytes());
        }
        let narrow = narrowed(code_page, &wide, Fields { words: 4, rooms: &[u32::try_from(room).unwrap()] }).unwrap();
        prop_assert_eq!(narrow.len(), room.saturating_add(4));
        prop_assert_eq!(&narrow.get(4..name.len().saturating_add(4)).unwrap(), &name.as_bytes());
    }

    #[test]
    fn prop_the_descriptions_have_their_sizes(at in 0_usize..6, kind in kind(), code_page in page(), size in any::<u32>(), icon in any::<u32>()) {
        let (_, driver) = every().into_iter().cycle().nth(at).unwrap();
        let told = details(code_page, driver, kind, Head { size, icon, width: Word::Narrow }).unwrap();
        prop_assert_eq!(told.len(), usize::try_from(driver_size(kind, Word::Narrow)).unwrap());
        prop_assert_eq!(told.get(..4), Some(&size.to_le_bytes()[..]));
        let wide = details(code_page, driver, Encoding::Wide, Head { size, icon, width: Word::Narrow }).unwrap();
        let again = described(code_page, wide, kind, Word::Narrow).unwrap();
        prop_assert_eq!(again.len(), told.len());
    }

    #[test]
    fn prop_the_tags_are_found_in_their_drivers(at in 0_usize..6, kind in kind(), code_page in page(), index in 0_u32..4, tag in 0_u32..20, asked in prop_oneof![Just(Query::Index), Just(Query::Tag), Just(Query::Largest)]) {
        let (_, driver) = every().into_iter().cycle().nth(at).unwrap();
        for row in [of(driver, asked, Asked { index, tag }), anywhere(asked, tag)].into_iter().flatten() {
            let ([found_index, found_tag, ..], _) = row;
            prop_assert!(asked != Query::Tag || found_tag == tag);
            prop_assert!(asked != Query::Index || found_index == index || found_tag == tag);
            let told = bytes(code_page, row, kind).unwrap();
            prop_assert_eq!(told.len(), usize::try_from(tag_size(kind)).unwrap().saturating_sub(4));
            let mut wide = vec![0; 4];
            wide.extend(bytes(code_page, row, Encoding::Wide).unwrap());
            prop_assert_eq!(tagged(code_page, wide, kind).unwrap(), told);
        }
    }
}
