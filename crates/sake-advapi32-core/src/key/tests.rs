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

/// 旗の下位 16 ビット: 一つずつの旗の組か、どの値でも。
fn low() -> impl Strategy<Value = u32> {
    prop_oneof![3 => prop::sample::select(vec![0u32, 1, 4, 5, 0x10, 0x11, 0x14, 0x15]), 1 => 0u32..0x1_0000]
}

proptest! {
    /// 鍵の値は旗の長さと塩から決まる: 長さはそのまま返り、取り出せる鍵だけに書き出しの許しが付き、塩は旗の言う 11 バイトか空。
    #[test]
    fn parameters_follow_the_shape(length in 5u32..=16, low in low(), digest in proptest::collection::vec(any::<u8>(), 16..21), which in prop_oneof![4 => 0u32..12, 1 => Just(0x1000), 1 => any::<u32>()]) {
        let bits = length << 3;
        let Some(key) = made(bits << 16 | low, &digest) else {
            prop_assert!(low & !0x15 != 0);
            return Ok(());
        };
        prop_assert_eq!(low & !0x15, 0);
        let number = |value: u32| Param::Value(value.to_le_bytes().to_vec());
        let salt = if low & 4 != 0 {
            digest.iter().copied().chain([0; 16]).skip(usize::try_from(length)?).take(11).collect()
        } else {
            vec![0; if length == 5 && low & 0x10 == 0 { 11 } else { 0 }]
        };
        let wanted = match which {
            2 => Param::Value(salt),
            6 => number(if low & 1 != 0 { 0x3F } else { 0x3B }),
            7 => number(CALG_RC4),
            8 => number(0),
            9 => number(bits),
            0x1000 => Param::BadType,
            _ => Param::Unmeasured,
        };
        prop_assert_eq!(key.param(which), wanted);
    }

    /// 暗号の旗は 0 と CRYPT_OAEP だけが通り、断りを測ったのは 0x1234 だけ。
    #[test]
    fn only_the_known_cipher_flags_pass(flags in prop_oneof![prop::sample::select(vec![0u32, 0x40, 0x1234]), any::<u32>()]) {
        let answer = cipher_flags(flags);
        prop_assert_eq!(answer.is_ok(), flags & !0x40 == 0);
        prop_assert_eq!(answer == Err(Refused::Flags), flags == 0x1234);
        prop_assert!(matches!(answer, Ok(()) | Err(Refused::Flags | Refused::Unmeasured)));
    }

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
