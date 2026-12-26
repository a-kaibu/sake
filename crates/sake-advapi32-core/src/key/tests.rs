//! 鍵の形と暗号の列。

use proptest::prelude::*;

use super::{CALG_RC4, Param, Rc4Key, Refused, Request, cipher_flags};

/// 旗 `flags` の鍵。
fn made(flags: u32, digest: &[u8]) -> Option<Rc4Key> {
    Some(Rc4Key::derive(Request { algorithm: CALG_RC4, flags }.shape().ok()?, digest))
}

/// 鍵の長さ (ビット) と塩。
fn answers(flags: u32) -> Option<(Param, Param)> {
    let digest: Vec<u8> = (0..20).collect();
    let key = made(flags, &digest)?;
    Some((key.param(9), key.param(2)))
}

#[test]
fn shapes_follow_the_flags() {
    let shape = |algorithm, flags| Request { algorithm, flags }.shape().map(|_| ());
    assert_eq!(shape(CALG_RC4, 0), Ok(()));
    assert_eq!(shape(0, 0), Err(Refused::Algorithm));
    assert_eq!(shape(0x8003, 0), Err(Refused::Algorithm));
    assert_eq!(shape(0x6603, 0), Err(Refused::Unmeasured));
    for bits in [8, 32, 41, 136, 160] {
        assert_eq!(shape(CALG_RC4, bits << 16), Err(Refused::Flags));
    }
    assert_eq!(shape(CALG_RC4, 2), Err(Refused::Flags));
    assert_eq!(shape(CALG_RC4, 0x200), Err(Refused::Unmeasured));
    assert_eq!(cipher_flags(0x40), Ok(()));
    assert_eq!(cipher_flags(0x1234), Err(Refused::Flags));
    assert_eq!(cipher_flags(1), Err(Refused::Unmeasured));
}

#[test]
fn salt_follows_the_shape() {
    let bits = |value: u32| Param::Value(value.to_le_bytes().to_vec());
    assert_eq!(answers(40 << 16), Some((bits(40), Param::Value(vec![0; 11]))));
    assert_eq!(answers(40 << 16 | 0x10), Some((bits(40), Param::Value(Vec::new()))));
    assert_eq!(answers(56 << 16), Some((bits(56), Param::Value(Vec::new()))));
    assert_eq!(answers(40 << 16 | 4), Some((bits(40), Param::Value((5..16).collect()))));
    assert_eq!(answers(0x14 | 128 << 16), Some((bits(128), Param::Value(vec![16, 17, 18, 19, 0, 0, 0, 0, 0, 0, 0]))));
}

proptest! {
    #[test]
    fn applying_twice_restores(digest in proptest::collection::vec(any::<u8>(), 16..21), data in proptest::collection::vec(any::<u8>(), 0..600), split in 0usize..600) {
        let Some(mut key) = made(0, &digest) else {
            return Err(TestCaseError::fail("the default shape is measured"));
        };
        let mut sealed = data.clone();
        let at = split.min(sealed.len());
        let (head, tail) = sealed.split_at_mut(at);
        key.apply(head);
        key.apply(tail);
        key.rewind();
        key.apply(&mut sealed);
        prop_assert_eq!(sealed, data);
    }
}
