//! プロパティの性質。Windows 実機との照合は sake の guest/ncryptprop.c の縦断試験。

use proptest::prelude::*;

use super::{Change, LastError, NAMES, Property, Query, null_object, provider_property, set_provider_property};
use crate::{Padding, Pointers};
use crate::ncrypt::{BUFFER_TOO_SMALL, Creation, Export, Flagged, NO_PERMISSION, NcryptKeys, Opening, Signing};
use crate::storage::{INVALID_HANDLE, NOT_SUPPORTED, SUCCESS};

/// 名前の単位の列。
fn units(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

/// 出力先の大きさ `room` で値を読む問い。
fn query(property: Property, room: Option<usize>) -> Query {
    Query { property: Some(property), room, size: room.unwrap_or(0), counted: true, flags: 0, pointers: Pointers::Four }
}

/// 値を書く。
fn change(property: Property, value: &[u8]) -> Change<'_> {
    Change { property: Some(property), value: Some(value), size: value.len(), flags: 0 }
}

/// 名前の無い鍵のハンドル。
fn created(keys: &mut NcryptKeys, algorithm: &str) -> u32 {
    let name = units(algorithm);
    keys.create(Creation { algorithm: Some(&name), name: None, spec: 0, flags: 0 }).unwrap().unwrap()
}

/// 鍵のプロパティの 32 ビットの値。
fn number(keys: &mut NcryptKeys, handle: u32, property: Property) -> u32 {
    let reading = keys.property(handle, query(property, Some(4))).unwrap();
    u32::from_le_bytes(reading.output.bytes.unwrap().try_into().unwrap())
}

/// 表の名前はそれぞれのプロパティで、大文字と小文字を変えた名前は他の名前。
#[test]
fn names_are_case_sensitive() {
    for (name, property) in NAMES {
        assert_eq!(Property::named(&units(name)), property, "{name}");
        assert_eq!(Property::named(&units(&name.to_ascii_uppercase())), Property::Other, "{name}");
        assert_eq!(Property::named(&units(&name.to_ascii_lowercase())), Property::Other, "{name}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順で書いても、長さは最後に書いた値、使い道と書き出しの決まりは最後に受けた値が読める。
    #[test]
    fn properties_match_a_model(rsa in any::<bool>(), writes in proptest::collection::vec((0usize..3, prop_oneof![any::<u32>(), 0u32..0x40, Just(2048), Just(384)]), 0..12)) {
        let mut keys = NcryptKeys::default();
        let handle = created(&mut keys, if rsa { "RSA" } else { "ECDSA_P384" });
        keys.opened_by(Opening { key: handle, provider: 7 });
        let (mut length, mut usage, mut policy) = (if rsa { 1024 } else { 384 }, 0x00FF_FFFF, 0);
        for (which, value) in writes {
            let property = [Property::Length, Property::Usage, Property::Policy][which];
            let status = keys.set_property(handle, change(property, &value.to_le_bytes())).unwrap().output.status;
            if property == Property::Length {
                length = value;
            } else if status == SUCCESS && property == Property::Usage {
                usage = value;
            } else if status == SUCCESS {
                policy = value | ((value >> 2) & 3);
            }
        }
        prop_assert_eq!(number(&mut keys, handle, Property::Length), length);
        prop_assert_eq!(number(&mut keys, handle, Property::Usage), usage);
        prop_assert_eq!(number(&mut keys, handle, Property::Policy), policy);
        prop_assert_eq!(number(&mut keys, handle, Property::Provider), 7);
        let small = keys.property(handle, query(Property::Usage, Some(3))).unwrap();
        prop_assert_eq!((small.output.status, small.output.length, small.output.bytes), (BUFFER_TOO_SMALL, Some(4), None));
    }

    /// "Name" の初めの問いだけが最後のエラーを 0 にする。
    #[test]
    fn only_the_first_name_question_clears_the_error(count in 1usize..6) {
        let mut keys = NcryptKeys::default();
        let handle = created(&mut keys, "ECDSA_P256");
        for number in 0..count {
            let reading = keys.property(handle, query(Property::Name, None)).unwrap();
            prop_assert_eq!(reading.last_error, (number == 0).then_some(LastError::Cleared));
        }
    }

    /// 署名は使い道に署名 (2) が在るときだけ、秘密の部分の書き出しは書き出しの決まりに 2 が立つときだけ出来る。
    #[test]
    fn usage_and_policy_decide_signing_and_export(usage in 0u32..16, policy in 0u32..16) {
        let mut keys = NcryptKeys::default();
        let handle = created(&mut keys, "ECDSA_P256");
        keys.set_property(handle, change(Property::Usage, &usage.to_le_bytes())).unwrap();
        keys.set_property(handle, change(Property::Policy, &policy.to_le_bytes())).unwrap();
        keys.finalize(Flagged { handle, flags: 0 }, [5; 32]).unwrap();
        let signing = Signing { padding: Padding::None, flags: 0, hash: &[1; 32], room: Some(64) };
        let signed = keys.sign(handle, signing, [6; 32]).unwrap().output.status;
        prop_assert_eq!(signed, if usage & 2 == 0 { NO_PERMISSION } else { SUCCESS });
        let kind = units("ECCPRIVATEBLOB");
        let exported = keys.export(handle, Export { kind: Some(&kind), room: Some(1024), flags: 0 }).unwrap();
        let allowed = (policy | ((policy >> 2) & 3)) & 2 != 0;
        prop_assert_eq!(exported.status, if allowed { SUCCESS } else { NOT_SUPPORTED });
        prop_assert_eq!(exported.bytes.is_some(), allowed);
    }

    /// 提供者はどのプロパティと大きさにも答え、大きさより多くは書かない。NULL のハンドルは何も書かない。
    #[test]
    fn a_provider_answers_every_property(at in 0usize..NAMES.len(), room in proptest::option::of(0usize..100)) {
        let property = NAMES[at].1;
        let reading = provider_property(query(property, room)).unwrap();
        prop_assert!(reading.output.bytes.as_ref().is_none_or(|bytes| room.is_some_and(|room| bytes.len() <= room)));
        let set = set_provider_property(change(Property::Length, &[0; 4])).unwrap();
        prop_assert_eq!(set.output.status, NOT_SUPPORTED);
        let null = null_object();
        prop_assert_eq!((null.output.status, null.output.length, null.output.bytes), (INVALID_HANDLE, None, None));
    }
}

proptest! {
    /// 表の名前はそのプロパティ、末尾に字を足すと他の名前。
    #[test]
    fn a_property_is_found_by_its_exact_name(at in 0..NAMES.len(), extra in 0x21u16..0x7F) {
        let (text, property) = NAMES[at];
        let mut name = units(text);
        prop_assert_eq!(Property::named(&name), property);
        name.push(extra);
        let longer = NAMES.iter().find(|(other, _)| units(other) == name).map_or(Property::Other, |&(_, property)| property);
        prop_assert_eq!(Property::named(&name), longer);
    }
}
