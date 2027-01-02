//! 並べたブロックの性質。

use sake_winapi::word::Word;
use proptest::prelude::*;

use super::{Attribute, Credential, Sizes, image};
use crate::store::header::{Header, Row};

/// ブロックの中の、番地 `at` からの `len` バイト。
fn at(block: &[u8], base: u32, address: u32, len: usize) -> Option<&[u8]> {
    let start = usize::try_from(address.checked_sub(base)?).ok()?;
    block.get(start..start.checked_add(len)?)
}

/// 番地 `address` の 4 バイト。
fn dword(block: &[u8], base: u32, address: u32) -> Option<u32> {
    at(block, base, address, 4).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes)
}

/// 番地の指すのが `value` (空なら番地 0)。
fn leads(block: &[u8], base: u32, address: Option<u32>, value: &[u8]) -> bool {
    match address {
        Some(0) => value.is_empty(),
        Some(address) => at(block, base, address, value.len()) == Some(value),
        None => false,
    }
}

/// 並べる中身。
fn credential() -> impl Strategy<Value = Credential> {
    let bytes = || proptest::collection::vec(any::<u8>(), 0..12);
    let attribute = (bytes(), any::<u32>(), bytes()).prop_map(|(keyword, flags, value)| Attribute { keyword, flags, value });
    (bytes(), proptest::option::of(bytes()), bytes(), proptest::collection::vec(attribute, 0..3), proptest::option::of(bytes())).prop_map(
        |(target, comment, blob, attributes, user)| Credential {
            flags: 0,
            kind: 1,
            target,
            comment,
            written: 7,
            blob,
            persist: 1,
            attributes,
            alias: None,
            user,
        },
    )
}

proptest! {
    /// 全ての番地はブロックの中の、その中身を指す。
    #[test]
    fn every_pointer_leads_to_its_content(list in proptest::collection::vec(credential(), 0..4), table in any::<bool>(), word in prop::sample::select(&Word::EACH), base in 1_u32..0x1000_0000) {
        let base = base.saturating_mul(4);
        let block = image(base, &list, table, word).unwrap_or_default();
        let sizes = Sizes::of(word);
        prop_assert_eq!((sizes.credential, sizes.attribute), if word.is_wide() { (80, 24) } else { (52, 16) });
        let number = |len: usize| u32::try_from(len).unwrap_or(0);
        let part = |address: u32| usize::try_from(address.wrapping_sub(base)).ok().and_then(|start| block.get(start..));
        for (index, one) in list.iter().enumerate() {
            let skip = if table { number(list.len()).saturating_mul(word.size()) } else { 0 };
            let start = base.saturating_add(skip).saturating_add(number(index).saturating_mul(number(sizes.credential)));
            if table {
                let entry = base.saturating_add(number(index).saturating_mul(word.size()));
                prop_assert_eq!(dword(&block, base, entry), Some(start));
            }
            let head = part(start).and_then(|bytes| Header::read(bytes, word)).unwrap_or_default();
            prop_assert_eq!((head.flags, head.kind, head.persist), (one.flags, one.kind, one.persist));
            prop_assert_eq!((head.size, head.count), (number(one.blob.len()), number(one.attributes.len())));
            prop_assert!(leads(&block, base, Some(head.target), &one.target));
            prop_assert!(leads(&block, base, Some(head.comment), one.comment.as_deref().unwrap_or(&[])));
            prop_assert!(leads(&block, base, Some(head.blob), &one.blob));
            prop_assert!(leads(&block, base, Some(head.alias), one.alias.as_deref().unwrap_or(&[])));
            prop_assert!(leads(&block, base, Some(head.user), one.user.as_deref().unwrap_or(&[])));
            let mut row = head.list;
            for attribute in &one.attributes {
                let read = part(row).and_then(|bytes| Row::read(bytes, word)).unwrap_or_default();
                prop_assert_eq!((read.flags, read.size), (attribute.flags, number(attribute.value.len())));
                prop_assert!(leads(&block, base, Some(read.keyword), &attribute.keyword));
                prop_assert!(leads(&block, base, Some(read.value), &attribute.value));
                row = row.saturating_add(number(sizes.attribute));
            }
        }
    }
}
