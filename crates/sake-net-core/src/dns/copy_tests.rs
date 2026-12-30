use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

use super::{Converting, Folding, MOST_STRINGS, Placement, Rule, Slot, Strings, Text, Typed, View, decode, head_length, leftovers, shape};

fn upper(unit: u16) -> u16 {
    if (u16::from(b'a')..=u16::from(b'z')).contains(&unit) { unit.saturating_sub(32) } else { unit }
}

const FOLDING: Folding = Folding { upper, ansi: CodePage::Western };
const CONVERTING: Converting = Converting { ansi: CodePage::Western };

fn view(kind: u16, name: &str, data: Vec<u8>) -> View {
    let length: u16 = sake_num::Clamped::clamped(data.len());
    View { kind, length, flags: 0, ttl: 0, reserved: 0, name: Some(name.as_bytes().to_vec()), data, texts: Vec::new(), buffers: Vec::new() }
}

proptest! {
    #[test]
    fn shapes_read_only_the_head(kind in prop_oneof![0u16..60, Just(249u16), Just(250), Just(0xFF02)], length in any::<u16>(), head in prop::collection::vec(any::<u8>(), 0..60), wide: bool) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let pointer = if wide { 8 } else { 4 };
        let head: Vec<u8> = head.into_iter().take(head_length(kind, width)).collect();
        if let Some(shaped) = shape(Typed { kind, length, width }, &head) {
            for slot in &shaped.slots {
                let end = match *slot {
                    Slot::Bytes { at, length } => at.saturating_add(length),
                    Slot::Text { at, .. } | Slot::Buffer { at, .. } => at.saturating_add(pointer),
                };
                prop_assert!(end <= shaped.used());
            }
            prop_assert_eq!(shaped.pointers, shaped.slots.iter().any(|slot| !matches!(slot, Slot::Bytes { .. })) || matches!(kind, 13 | 16 | 19 | 20));
        } else {
            prop_assert!(matches!(kind, 13 | 16 | 19 | 20));
            // 頭が 4 バイトより短ければ、無いバイトは 0 と読む。
            let mut count = [0; 4];
            for (to, from) in count.iter_mut().zip(&head) {
                *to = *from;
            }
            prop_assert!(usize::try_from(u32::from_le_bytes(count)).is_ok_and(|count| count > MOST_STRINGS));
        }
    }

    #[test]
    fn charsets_come_from_the_flags(flags in any::<u32>()) {
        let read = Strings::from_flags(flags);
        let number = flags >> 3 & 3;
        prop_assert_eq!(read, Strings::from_number(number));
        prop_assert_eq!(read.map(Strings::number), (number != 0).then_some(number));
    }

    #[test]
    fn text_comparison_matches_a_model(left in "[a-cA-C.]{0,6}", right in "[a-cA-C.]{0,6}") {
        let (one, other) = (Some(left.as_bytes()), Some(right.as_bytes()));
        prop_assert_eq!(FOLDING.equal(Rule::Exact, Strings::Utf8, one, other), Ok(left == right));
        prop_assert_eq!(FOLDING.equal(Rule::Fold, Strings::Utf8, one, other), Ok(left.eq_ignore_ascii_case(&right)));
        let cut = |name: &str, other: &str| if name.len() == other.len().saturating_add(1) { name.strip_suffix('.').absent(Absent::NotFound, name).to_ascii_uppercase() } else { name.to_ascii_uppercase() };
        prop_assert_eq!(FOLDING.equal(Rule::Name, Strings::Utf8, one, other), Ok(cut(&left, &right) == cut(&right, &left)));
        prop_assert_eq!(FOLDING.equal(Rule::Name, Strings::Utf8, one, None), Ok(false));
        prop_assert_eq!(decode(left.as_bytes(), Strings::Ansi, CodePage::Western), Text::Units(left.encode_utf16().collect()));
    }

    #[test]
    fn records_equal_themselves_and_ignore_the_ttl(kind in 1u16..60, data in prop::collection::vec(any::<u8>(), 52..56), ttl in any::<u32>(), reserved in any::<u32>(), section in 0u32..8, wide: bool) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        prop_assume!(!matches!(kind, 13 | 16 | 19 | 20));
        let head: Vec<u8> = data.iter().copied().take(head_length(kind, width)).collect();
        let shaped = shape(Typed { kind, length: 36, width }, &head).ok_or_else(|| TestCaseError::reject("多すぎる文字列"))?;
        let mut first = view(kind, "a.example", data);
        first.texts = vec![Some(b"t.example".to_vec()); shaped.slots.len()];
        let mut second = first.clone();
        second.ttl = ttl;
        second.reserved = reserved;
        second.flags = section;
        prop_assert_eq!(FOLDING.same(&first, &second, &shaped, Strings::Utf8), Ok(true));
        second.flags = 0x1_0000;
        prop_assert_eq!(FOLDING.same(&first, &second, &shaped, Strings::Utf8), Ok(false));
    }

    #[test]
    fn sets_split_where_keys_change(kinds in (1u16..4, 1u16..4), sections in (0u32..4, 0u32..4), names in ("[ab]{1,2}", prop::option::of("[abAB]{1,2}"))) {
        let mut head = view(kinds.0, &names.0, Vec::new());
        head.flags = sections.0;
        let mut next = view(kinds.1, "", Vec::new());
        next.flags = sections.1;
        next.name = names.1.as_ref().map(|name| name.as_bytes().to_vec());
        let same_owner = names.1.as_ref().is_none_or(|name| name.eq_ignore_ascii_case(&names.0));
        let split = kinds.0 != kinds.1 || sections.0 != sections.1 || !same_owner;
        prop_assert_eq!(FOLDING.begins_set(&head, &next, Strings::Utf8), Ok(split));
    }

    #[test]
    fn leftovers_have_no_partner(matrix in prop::collection::vec(prop::collection::vec(any::<bool>(), 4), 0..5)) {
        let (alone, rest) = leftovers(&matrix, 4);
        for second in &rest {
            prop_assert!(matrix.iter().all(|row| !row.get(*second).is_some_and(|&same| same)));
        }
        for first in 0..matrix.len() {
            let partner = matrix.get(first).is_some_and(|row| row.iter().enumerate().any(|(second, same)| *same && matrix.iter().take(first).all(|before| !before.get(second).is_some_and(|&same| same))));
            prop_assert_eq!(!alone.contains(&first), partner);
        }
    }

    #[test]
    fn converting_keeps_ascii_and_ends_with_zero(text in "[ -~]{0,8}", to in prop::sample::select(vec![Strings::Wide, Strings::Utf8, Strings::Ansi])) {
        let converted = CONVERTING.convert(text.as_bytes(), Strings::Utf8, to).ok_or_else(|| TestCaseError::fail("直せる"))?;
        let width = if to == Strings::Wide { 2 } else { 1 };
        prop_assert_eq!(converted.len(), text.len().saturating_add(1).saturating_mul(width));
        prop_assert!(converted.iter().rev().take(width).all(|&byte| byte == 0));
        prop_assert_eq!(CONVERTING.convert(&[0xFF], Strings::Utf8, to), None);
    }

    #[test]
    fn copies_keep_the_header_and_convert_strings(flags in any::<u32>(), ttl in any::<u32>(), name in prop::option::of("[a-z]{1,8}"), target in "[a-z]{1,8}", at in 0x1000u32..0x2000) {
        let shaped = shape(Typed { kind: 5, length: 4, width: Word::Narrow }, &[]).ok_or_else(|| TestCaseError::reject("CNAME の形"))?;
        let source = View { kind: 5, length: 4, flags, ttl, reserved: 3, name: name.as_ref().map(|name| name.as_bytes().to_vec()), data: vec![0; 4], texts: vec![Some(target.as_bytes().to_vec())], buffers: Vec::new() };
        let copied = CONVERTING.copy(&source, &shaped, Strings::Utf8, Strings::Utf8).ok_or_else(|| TestCaseError::fail("写せる"))?;
        prop_assert_eq!(copied.flags, flags & 0x1_0007 | 2 << 3 | 0x1000);
        let block = copied.block(Placement { at, next: 7 }, None);
        prop_assert_eq!(block.len(), copied.block_length(false));
        prop_assert_eq!(block.get(..4), Some(&7u32.to_le_bytes()[..]));
        let pointer = block.get(24..28).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes).ok_or_else(|| TestCaseError::fail("番地"))?;
        prop_assert!(block.get(<usize as sake_num::Clamped<u32>>::clamped(pointer.saturating_sub(at))..).is_some_and(|rest| rest.starts_with(target.as_bytes())));
        let shared = copied.block(Placement { at, next: 0 }, Some(0x55));
        prop_assert_eq!(shared.len(), copied.block_length(true));
        prop_assert_eq!(shared.get(4..8), Some(&0x55u32.to_le_bytes()[..]));
        if let Some(name) = &name {
            prop_assert!(block.get(copied.name_offset()..).is_some_and(|rest| rest.starts_with(name.as_bytes())));
        }
        prop_assert_eq!(copied.name_address(at), if name.is_some() { at.wrapping_add(sake_num::Clamped::clamped(copied.name_offset())) } else { 0 });
        let no_target = View { texts: vec![None], ..source };
        prop_assert_eq!(CONVERTING.copy(&no_target, &shaped, Strings::Utf8, Strings::Wide), None);
    }
}
