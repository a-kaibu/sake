use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::word::Word;

use super::{Charset, Extraction, Item, Mark, Outcome, Placement, Record, Section, extract};

fn item() -> impl Strategy<Value = Item> {
    prop_oneof![
        prop::collection::vec(any::<u8>(), 0..12).prop_map(Item::Bytes),
        (prop::collection::vec(any::<u8>(), 0..12), any::<bool>()).prop_map(|(bytes, counted)| Item::Pointer { bytes, counted }),
        Just(Item::Null),
    ]
}

fn record() -> impl Strategy<Value = Record> {
    (prop::option::of(prop::collection::vec(any::<u8>(), 1..12)), any::<u16>(), prop::collection::vec(item(), 0..5))
        .prop_map(|(name, kind, items)| Record { name, kind, section: Section::Answer, ttl: 5, class: 1, mark: Mark::Raw, charset: Charset::Utf8, items })
}

/// 見出しと、質問の無い節のレコードを並べた電文。型と中身はでたらめ。
fn message() -> impl Strategy<Value = Vec<u8>> {
    let one = (prop::sample::select(vec![1u16, 2, 5, 6, 12, 15, 16, 25, 33, 35, 41, 46, 47, 50, 51, 52, 64, 249, 250, 99, 0xFF01]), prop::collection::vec(any::<u8>(), 0..40))
        .prop_map(|(kind, data)| {
            let length = u16::try_from(data.len()).unwrap_or(u16::MAX);
            [&[1, b'a', 0], &kind.to_be_bytes()[..], &[0, 1, 0, 0, 0, 1], &length.to_be_bytes(), &data].concat()
        });
    let built = (prop::collection::vec(one, 0..5), 0..5u16, 0..3u16, 0..3u16, any::<u8>(), 0..5u8).prop_map(|(records, answers, authorities, additions, flags, rcode)| {
        let mut message = vec![0, 0, flags, rcode];
        for count in [0, answers, authorities, additions] {
            message.extend(count.to_le_bytes());
        }
        message.extend(records.concat());
        message
    });
    prop_oneof![built, prop::collection::vec(any::<u8>(), 0..80)]
}

proptest! {
    #[test]
    fn never_panics_and_keeps_sections_in_order(bytes in message(), wide: bool) {
        let charset = if wide { Charset::Wide } else { Charset::Utf8 };
        match extract(&bytes, charset, CodePage::Western) {
            Outcome::Short => prop_assert!(bytes.len() <= 12),
            Outcome::Unconvertible => prop_assert!(false),
            Outcome::Done(Extraction { status, records, .. }) => {
                prop_assert!(bytes.len() > 12);
                let sections: Vec<u32> = records.iter().map(|record| match record.section {
                    Section::Answer => 1,
                    Section::Authority => 2,
                    Section::Additional => 3,
                }).collect();
                prop_assert!(sections.is_sorted());
                let rcode = bytes.get(3).map_or(0, |byte| u32::from(byte & 0x0F));
                if rcode != 0 && rcode != 3 {
                    prop_assert_eq!(status, 9000_u32.saturating_add(rcode));
                    prop_assert!(records.is_empty());
                }
            }
        }
    }

    #[test]
    fn blocks_hold_their_own_pointers(record in record(), at in 0..0x7000_0000_u32, next: u32, wide: bool) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let size = if wide { 8 } else { 4 };
        let align = if wide { 8 } else { 1 };
        let block = record.block(Placement { at, next }, width);
        prop_assert_eq!(block.len(), record.block_length(width));
        let word = |offset: usize| block.get(offset..).and_then(|rest| rest.first_chunk::<4>()).copied().map(u32::from_le_bytes);
        prop_assert_eq!(word(0), Some(next));
        // 番地の欄が指す先に、渡したバイトがある。
        let pointed = |address: u32, bytes: &[u8]| {
            let start = usize::try_from(address.wrapping_sub(at)).ok()?;
            Some(block.get(start..start.checked_add(bytes.len())?) == Some(bytes))
        };
        if let Some(name) = &record.name {
            let found = word(size).and_then(|address| pointed(address, name));
            prop_assert_eq!(found, Some(true));
        } else {
            prop_assert_eq!(word(size), Some(0));
        }
        let head = size.saturating_mul(2).saturating_add(16);
        let mut offset = head;
        let mut counted = 0usize;
        for item in &record.items {
            match item {
                Item::Bytes(bytes) => offset = offset.saturating_add(bytes.len()),
                Item::Null => {
                    offset = offset.saturating_sub(head).next_multiple_of(align).saturating_add(head);
                    prop_assert_eq!(word(offset), Some(0));
                    offset = offset.saturating_add(size);
                }
                Item::Pointer { bytes, counted: counts } => {
                    offset = offset.saturating_sub(head).next_multiple_of(align).saturating_add(head);
                    let found = word(offset).and_then(|address| pointed(address, bytes));
                    prop_assert_eq!(found, Some(true));
                    offset = offset.saturating_add(size);
                    if *counts {
                        counted = counted.saturating_add(bytes.len());
                    }
                }
            }
        }
        if record.items.iter().any(|item| !matches!(item, Item::Bytes(_))) {
            offset = offset.saturating_sub(head).next_multiple_of(align).saturating_add(head);
        }
        prop_assert_eq!(usize::from(record.data_length(width)), offset.saturating_sub(head).saturating_add(counted));
    }
}
