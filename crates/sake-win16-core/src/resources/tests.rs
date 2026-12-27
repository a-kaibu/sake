//! 資源の並べ方と、読み込んだ塊の数えの試験。

use proptest::prelude::*;

use super::*;

/// バイトの値に 0x100 を付けて符号にする。
struct Marked;

impl Widen for Marked {
    fn widen(&self, text: &[u8]) -> Option<Vec<u16>> {
        Some(text.iter().map(|byte| marked(*byte)).collect())
    }
}

const fn marked(byte: u8) -> u16 {
    u16::from_le_bytes([byte, 1])
}

/// 16 個の文字列の束。
fn bundle() -> impl Strategy<Value = Vec<Vec<u8>>> {
    prop::collection::vec(prop::collection::vec(any::<u8>(), 0..6), 16)
}

proptest! {
    /// 読み込んだ回数だけ返すと無くなり、それまでは同じ塊を渡す。知らない塊は変えない。
    #[test]
    fn a_resource_lives_as_long_as_its_users(rva: u32, stored in (any::<u32>(), any::<u32>()), handle: u32, more in 0_usize..6) {
        let stored = Stored { rva: stored.0, len: stored.1 };
        let mut resources = Loadable::new(core::iter::once((rva, stored)).collect());
        prop_assert_eq!(resources.stored(rva), Some(stored));
        prop_assert_eq!(resources.stored(rva.wrapping_add(1)), None);
        prop_assert_eq!(resources.again(rva), None);
        resources.placed(rva, Block(handle));
        for _ in 0..more {
            prop_assert_eq!(resources.again(rva), Some(handle));
        }
        prop_assert_eq!(resources.free(handle.wrapping_add(1)), Freed::Unknown);
        for _ in 0..more {
            prop_assert_eq!(resources.free(handle), Freed::Used);
        }
        prop_assert_eq!(resources.free(handle), Freed::Gone);
        prop_assert_eq!(resources.free(handle), Freed::Unknown);
        prop_assert_eq!(resources.again(rva), None);
    }

    /// 基底からの位置と番地は行き来でき、基底より前は断る。
    #[test]
    fn a_stored_place_and_its_address_agree(base in 1_u32..0x7000_0000, rva in 0_u32..0x100_0000, before in 0_u32..0x7000_0000) {
        let at = Stored { rva, len: 0 }.at(Va::new(base));
        prop_assert_eq!(place(Va::new(base), at.get()), Some(rva));
        if before < base {
            prop_assert_eq!(place(Va::new(base), before), None);
        }
    }

    /// 並べた中身は 16 バイトごとに揃い、表の指す所に文字列の束の UTF-16 か元の中身があり、元の中身の範囲も引ける。
    #[test]
    fn every_resource_is_found_where_the_table_says(strings in prop::collection::vec(bundle(), 0..3), others in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..40), 0..4)) {
        let name = |at: usize| Id::Number(u16::try_from(at).unwrap());
        let packed = |texts: &[Vec<u8>]| texts.iter().flat_map(|text| [&[u8::try_from(text.len()).unwrap()][..], text].concat()).collect::<Vec<u8>>();
        let mut listed: Vec<Resource> = strings.iter().enumerate().map(|(at, texts)| Resource { kind: Id::Number(STRING), name: name(at), bytes: packed(texts) }).collect();
        listed.extend(others.iter().enumerate().map(|(at, bytes)| Resource { kind: Id::Number(10), name: name(at), bytes: bytes.clone() }));
        let (bytes, table, stored) = image(&listed, &Marked).unwrap();
        let slice = |rva: u32, len: u32| bytes.iter().skip(usize::try_from(rva).unwrap()).take(usize::try_from(len).unwrap()).copied().collect::<Vec<u8>>();
        for resource in &listed {
            let found = table.languages(&key(&resource.kind), &key(&resource.name))[0];
            prop_assert!(found.rva > 0 && found.rva.is_multiple_of(16));
            let expected = if let (Id::Number(STRING), Id::Number(name)) = (&resource.kind, &resource.name) {
                let texts = &strings[usize::from(*name)];
                texts.iter().flat_map(|text| std::iter::once(u16::try_from(text.len()).unwrap()).chain(text.iter().map(|byte| marked(*byte)))).flat_map(u16::to_le_bytes).collect()
            } else {
                resource.bytes.clone()
            };
            prop_assert_eq!(slice(found.rva, found.size), expected);
            let original = stored.get(&found.rva).unwrap();
            prop_assert_eq!(&slice(original.rva, original.len), &resource.bytes);
        }
        // 途中で終わる束は断る。
        let short = Resource { kind: Id::Number(STRING), name: name(0), bytes: vec![1] };
        prop_assert!(image(&[short], &Marked).is_none());
    }
}
