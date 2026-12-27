//! 鍵と置き場のファイル名の性質。

use proptest::prelude::*;

use super::{Key, explicit, namespace_of, wide};
use crate::store::Kind;

/// CI の windows-2025 で資格情報を一つ書いて現れたファイル名 (guest/credorder.golden の並びの元)。
#[test]
fn file_names_match_windows() {
    for (kind, target, name) in [
        (Kind::Generic, "a", "F22896018C4BAA221A0479908071CC84"),
        (Kind::Generic, "b", "575AA3291FAE47533035E50CE1BD03EB"),
        (Kind::Generic, "A", "AA478B9814B8347835F6DE08AAD0FC9B"),
        (Kind::Generic, "aa", "988C5AF264F8708DC71E2066EB9558D4"),
        (Kind::DomainPassword, "a", "4384380A571571B0664130B0A5CE8167"),
        (Kind::Generic, "WindowsLive:target=virtualapp/didlogical", "DFBE70A7E5CC19A398EBF1B96859CE5D"),
        (Kind::Generic, "sake-order-Foo:target=Bar", "A24E822A4E1446D80F2C80CF68F750E6"),
        (Kind::Generic, "sake-order-n:batch=z", "15DCA94FD3B44D681CFCB6F0B97575C7"),
        (Kind::Generic, "sake-order-n:Target=z", "B5C3314729DE525420D7B1C1DA2AD320"),
        (Kind::Generic, "sake-order-n:foo=z", "6B3661F658447616093A576C622E6464"),
        (Kind::Generic, "sake-order-n:target=p:target=q", "C8EE9CDD5A50621DE3A0B58A67BA89B8"),
        (Kind::DomainPassword, "sake-order-host", "682ABFEE96060812CCB971C88DA4F166"),
        (Kind::DomainPassword, "sake-order-d\\u", "EE8AFFAA832B0B6186203F1BEAF3DAA7"),
        (Kind::DomainPassword, "Domain:target=sake-order-q", "9A004D1CB87121D7D2628BE70AEDC5E9"),
        (Kind::DomainVisible, "sake-order-d\\v", "975E337453D11F77F4F58DF7455044BA"),
        (Kind::GenericCertificate, "sake-order-c", "2EF6B9CF71A4F898BF50B9AE70A07DE2"),
    ] {
        let digest = Key::stored(kind, &wide(target)).file_name(kind);
        let hex = digest.iter().fold(String::new(), |hex, byte| hex + &format!("{byte:02X}"));
        assert_eq!(hex, name, "{target}");
    }
}

proptest! {
    #[test]
    fn full_names_split_back_into_their_keys(namespace in "[a-z]{1,6}", name in "[a-z:=]{1,8}", attribute in 0_usize..9) {
        let key = Key { namespace: wide(&namespace), attribute, name: wide(&name) };
        prop_assert_eq!(explicit(&key.full()), Some(key.clone()));
        let shouted: Vec<u16> = key.full().iter().map(|&unit| if (0x61..=0x7A).contains(&unit) { unit ^ 0x20 } else { unit }).collect();
        prop_assert_eq!(explicit(&shouted).map(|found| found.same(&key)), Some(true));
    }

    #[test]
    fn namespaces_belong_to_their_kinds(name in "[a-z]{1,8}") {
        let legacy = Key::parse(Kind::Generic, &wide(&format!("LegacyGeneric:target={name}")));
        let plain = Key::parse(Kind::Generic, &wide(&name));
        prop_assert_eq!(legacy, plain.clone());
        prop_assert_eq!(plain.map(|key| key.is_default(Kind::Generic)), Some(true));
        prop_assert_eq!(Key::parse(Kind::Generic, &wide(&format!("Domain:target={name}"))), None);
        prop_assert_eq!(Key::parse(Kind::DomainPassword, &wide(&format!("x:target={name}"))), None);
        prop_assert_eq!(Key::parse(Kind::Generic, &wide(&format!("{name}:target="))), None);
        let visible = Key::parse(Kind::DomainVisible, &wide(&format!("d\\{name}")));
        prop_assert_eq!(visible.map(|key| key.is_default(Kind::DomainVisible)), Some(false));
    }

    #[test]
    fn file_names_depend_on_the_case_and_the_kind(name in "[a-z]{1,8}") {
        let digest = |kind: Kind, name: &str| Key::stored(kind, &wide(name)).file_name(kind);
        prop_assert_eq!(digest(Kind::DomainVisible, &name), digest(Kind::Generic, &name));
        prop_assert_ne!(digest(Kind::Generic, &name.to_ascii_uppercase()), digest(Kind::Generic, &name));
        prop_assert_ne!(digest(Kind::GenericCertificate, &name), digest(Kind::Generic, &name));
        prop_assert_eq!(digest(Kind::Generic, &format!("{}:target={name}", namespace_of(Kind::Generic))), digest(Kind::Generic, &name));
    }
}
