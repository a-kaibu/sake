//! 並べたブロックの性質。

use proptest::prelude::*;

use super::{ATTRIBUTE_SIZE, Attribute, CREDENTIAL_SIZE, Credential, image};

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
    fn every_pointer_leads_to_its_content(list in proptest::collection::vec(credential(), 0..4), table in any::<bool>(), base in 1_u32..0x1000_0000) {
        let base = base.saturating_mul(4);
        let block = image(base, &list, table).unwrap_or_default();
        let mut index = 0_u32;
        for one in &list {
            let size = u32::try_from(CREDENTIAL_SIZE).unwrap_or(0);
            let skip = if table { u32::try_from(list.len()).unwrap_or(0).saturating_mul(4) } else { 0 };
            let start = base.saturating_add(skip).saturating_add(index.saturating_mul(size));
            if table {
                prop_assert_eq!(dword(&block, base, base.saturating_add(index.saturating_mul(4))), Some(start));
            }
            let field = |number: u32| dword(&block, base, start.saturating_add(number.saturating_mul(4)));
            prop_assert!(leads(&block, base, field(2), &one.target));
            prop_assert!(leads(&block, base, field(3), one.comment.as_deref().unwrap_or(&[])));
            prop_assert!(leads(&block, base, field(7), &one.blob));
            prop_assert!(leads(&block, base, field(12), one.user.as_deref().unwrap_or(&[])));
            let rows = field(10).unwrap_or(0);
            let mut row = rows;
            for attribute in &one.attributes {
                prop_assert!(leads(&block, base, dword(&block, base, row), &attribute.keyword));
                prop_assert!(leads(&block, base, dword(&block, base, row.saturating_add(12)), &attribute.value));
                row = row.saturating_add(u32::try_from(ATTRIBUTE_SIZE).unwrap_or(0));
            }
            index = index.saturating_add(1);
        }
    }
}
