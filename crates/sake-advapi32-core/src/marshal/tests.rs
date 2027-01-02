use proptest::prelude::*;

use sake_winapi::word::Word;
use super::{Array, CERT_SIZE, Credential, Kind, session_types, unmarshal};

fn wide(text: &[u8]) -> Vec<u16> {
    text.iter().map(|&byte| u16::from(byte)).collect()
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Windows で測った名前 (guest/credmarshal.golden)。
#[test]
fn measured_names() {
    assert_eq!(Credential::Cert([0; 20]).marshal(), b"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    assert_eq!(Credential::UsernameTarget(units("test1")).marshal(), b"@@CKAAAAA0BQZAMHA0BQMAA");
    assert_eq!(Credential::BinaryBlob(vec![0xF8, 0xF9]).marshal(), b"@@D\x07\x08\x0c\x0a\x0dCAAAAA4nP");
    assert_eq!(Credential::SystemBlob(vec![0xF8, 0xF9]).marshal(), b"@@F\x08\x07\x0c\x0a\x0dCAAAAA4nP");
    for (name, kind, read) in [
        ("@@@", None, false),
        ("plain", None, false),
        ("@@A", Some(0), false),
        ("@@-", Some(63), false),
        ("@@BXlmblBAAAAAAAAAAAAAAAAAAAAA", Some(1), true),
        ("@@BAAAAAAAAAAAAAAAAAAAAAAAAAAAA", Some(1), false),
        ("@@CEAAAAA0BQZA-", Some(2), true),
        ("@@CEAAAAA0BQZAAA", Some(2), false),
        ("@@CAAAAAA", Some(2), false),
        ("@@CBAAAAA0B", Some(2), false),
        ("@@CA-----0BQZAMHA0BA", Some(2), false),
        ("@@ccAAAAA0BA", Some(28), false),
        ("@@D\u{7}\u{8}\u{c}\n\rBAAAAA4D", Some(3), false),
        ("@@F\u{7}\u{8}\u{c}\n\rCAAAAA4nP", Some(5), false),
    ] {
        let answer = unmarshal(&units(name));
        assert_eq!((answer.kind, answer.credential.is_some()), (kind, read), "{name:?}");
    }
}

fn any_credential() -> impl Strategy<Value = Credential> {
    let user = || proptest::collection::vec(any::<u16>(), 1..40);
    let bytes = || proptest::collection::vec(any::<u8>(), 1..80);
    prop_oneof![
        any::<[u8; 20]>().prop_map(Credential::Cert),
        user().prop_map(Credential::UsernameTarget),
        user().prop_map(Credential::PackedUsername),
        bytes().prop_map(Credential::SystemBlob),
    ]
}

proptest! {
    /// 区切りは隙間なく並び、合わせて項目の数になり、1 から 6 だけが 3。
    #[test]
    fn session_types_cover_the_count(count in 0_u32..5000, into: u32) {
        let mut all = Vec::new();
        for chunk in session_types(count, Array(into)) {
            prop_assert_eq!(usize::try_from(chunk.at.wrapping_sub(into)), Ok(all.len()));
            all.extend(chunk.bytes);
        }
        let (items, rest) = all.as_chunks::<4>();
        prop_assert!(rest.is_empty());
        prop_assert_eq!(u32::try_from(items.len()), Ok(count));
        for (kind, &item) in items.iter().enumerate() {
            prop_assert_eq!(u32::from_le_bytes(item), if (1..7).contains(&kind) { 3 } else { 0 });
        }
    }

    /// 構造体は [`Credential::stored_length`] の長さで、番地の欄は欄の直後を指し、そこに中身がある。
    #[test]
    fn a_stored_credential_points_at_its_own_bytes(credential in any_credential(), at: u32, width in prop::sample::select(&Word::EACH)) {
        let stored = credential.stored(at, width);
        prop_assert_eq!(stored.as_ref().map(Vec::len), Some(credential.stored_length(width)));
        let stored = stored.unwrap_or_default();
        let (words, _) = stored.as_chunks::<4>();
        let word = |index: usize| words.get(index).copied().map(u32::from_le_bytes);
        let pointer = |value: u32| width.address(value);
        let head: usize = if width.is_wide() { 8 } else { 4 };
        match &credential {
            Credential::Cert(hash) => {
                prop_assert_eq!(word(0), Some(CERT_SIZE));
                prop_assert_eq!(stored.get(4..), Some(hash.as_slice()));
            }
            Credential::UsernameTarget(user) | Credential::PackedUsername(user) => {
                let inner = pointer(at.wrapping_add(u32::try_from(head).unwrap_or(0)));
                prop_assert_eq!(stored.get(..head), Some(inner.as_slice()));
                let text: Vec<u8> = user.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
                prop_assert_eq!(stored.get(head..), Some(text.as_slice()));
            }
            Credential::BinaryBlob(bytes) | Credential::SystemBlob(bytes) => {
                prop_assert_eq!(word(0), u32::try_from(bytes.len()).ok());
                let data = head.saturating_mul(2);
                let inner = pointer(at.wrapping_add(u32::try_from(data).unwrap_or(0)));
                prop_assert_eq!(stored.get(head..data), Some(inner.as_slice()));
                prop_assert_eq!(stored.get(data..), Some(bytes.as_slice()));
            }
        }
    }

    /// 直した名前は元の資格情報に戻り、1 文字多くも少なくも読めない。
    #[test]
    fn every_credential_reads_back(credential in any_credential()) {
        let mut name = wide(&credential.marshal());
        let answer = unmarshal(&name);
        prop_assert_eq!(answer.credential.as_ref(), Some(&credential));
        prop_assert!(answer.kind.and_then(Kind::from_number).is_some());
        name.push(u16::from(b'A'));
        prop_assert_eq!(unmarshal(&name).credential, None);
        name.truncate(name.len().saturating_sub(2));
        prop_assert_eq!(unmarshal(&name).credential, None);
    }

    /// どんな単位の並びを読んでも止まらない。
    #[test]
    fn any_name_is_answered(rest in proptest::collection::vec(any::<u16>(), 0..64)) {
        let mut name = units("@@");
        name.extend(rest);
        prop_assert!(unmarshal(&name).kind.is_none_or(|kind| kind < 64));
    }
}
