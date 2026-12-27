use super::{LIST, Root, all, anchored, anchored_in};
use crate::authenticode::{Checked, Key, check};
use crate::fixture;
use proptest::prelude::*;

fn chain_of(file: &[u8]) -> Vec<crate::signed::Certificate<'_>> {
    match check(file) {
        Checked::Chain(chain) => chain,
        other @ (Checked::Unsigned | Checked::UnknownForm | Checked::Unmeasured | Checked::BadDigest | Checked::BadCertificate) => panic!("{other:?}"),
    }
}

/// 一覧の件数と大きさは docs/measured/wintrust.md の表と同じ。
#[test]
fn the_whole_list_reads() {
    assert_eq!(all().count(), 143);
    let read: usize = all()
        .map(|root| {
            let key = match root.key {
                Key::Rsa(bytes) | Key::P256(bytes) | Key::P384(bytes) => bytes,
            };
            [root.subject.len(), key.len(), 5].into_iter().sum::<usize>()
        })
        .sum();
    assert_eq!(read, LIST.len());
}

#[test]
fn the_test_roots_are_not_trusted() {
    for name in ["SIGNED", "CHAINED"] {
        let file = fixture::bytes(name);
        assert_eq!(anchored(&chain_of(&file)), Some(false));
    }
}

/// 一覧にルートがあれば、ルートを含む鎖も、ルートを除いた鎖も信じる。
#[test]
fn a_listed_root_anchors_the_chain() {
    let file = fixture::bytes("CHAINED");
    let chain = chain_of(&file);
    let top = chain.last().unwrap();
    let root = Root { subject: top.subject, key: Key::of(top).unwrap() };
    assert_eq!(anchored_in(&chain, std::iter::once(root)), Some(true));
    assert_eq!(anchored_in(&chain[..chain.len().saturating_sub(1)], std::iter::once(root)), Some(true));
    assert_eq!(anchored_in(&chain[..1], std::iter::once(root)), Some(false));
}

proptest! {
    #[test]
    fn a_root_with_another_key_does_not_anchor(at in 0_usize..270, mask in 1_u8..=255) {
        let file = fixture::bytes("CHAINED");
        let chain = chain_of(&file);
        let top = chain.last().unwrap();
        let mut key = top.key.bytes.to_vec();
        let at = at.checked_rem(key.len()).unwrap();
        key[at] ^= mask;
        let root = Root { subject: top.subject, key: Key::Rsa(&key) };
        prop_assert_ne!(anchored_in(&chain[..chain.len().saturating_sub(1)], std::iter::once(root)), Some(true));
    }

    #[test]
    fn an_empty_chain_has_no_answer(bytes in proptest::collection::vec(any::<u8>(), 0..8)) {
        let answer = anchored_in(&[], std::iter::once(Root { subject: &bytes, key: Key::Rsa(&bytes) }));
        prop_assert!(answer.is_none());
    }
}
