//! AES の鍵の性質と、実機の記録 (guest/cryptaes.golden) の値。

use proptest::prelude::*;
use sake_cng_core::{Hash, Running};

use super::{AesKey, BLOCK, Bits, Mode, padded, unpadded};
use crate::key::Refused;

/// "password" を `hash` に通した値から作る鍵。
fn derived(bits: Bits, hash: Hash) -> AesKey {
    let mut running = Running::new(hash);
    running.add(b"password");
    AesKey::derive(bits, false, (hash, &running.value()))
}

/// 記録の平文 (i 番目が 5i+1) の初めの `length` バイト。
fn plain(length: u8) -> Vec<u8> {
    (0..length).map(|at| at.wrapping_mul(5).wrapping_add(1)).collect()
}

#[test]
fn derived_keys_match_windows() {
    let first = |bits: Bits, hash| {
        let mut key = derived(bits, hash);
        assert_eq!((key.bits(), key.exportable()), (bits, false));
        let mut data = padded(plain(20));
        key.seal(&mut data, true);
        data.first_chunk::<4>().copied().map(u32::from_be_bytes)
    };
    assert_eq!(first(Bits::B128, Hash::Md5), Some(0x4e0d_64b9));
    assert_eq!(first(Bits::B128, Hash::Sha1), Some(0x0069_ac12));
    assert_eq!(first(Bits::B128, Hash::Sha256), Some(0x2a85_a5ed));
    assert_eq!(first(Bits::B192, Hash::Md5), Some(0xa8d9_e1bd));
    assert_eq!(first(Bits::B192, Hash::Sha1), Some(0x0324_c966));
    assert_eq!(first(Bits::B192, Hash::Sha256), Some(0xb354_d6a2));
    assert_eq!(first(Bits::B256, Hash::Md5), Some(0xc5b8_ae18));
    assert_eq!(first(Bits::B256, Hash::Sha1), Some(0x6be3_a316));
    assert_eq!(first(Bits::B256, Hash::Sha256), Some(0xeef9_034c));
}

#[test]
fn requests_follow_the_flags() {
    for bits in [Bits::B128, Bits::B192, Bits::B256] {
        assert_eq!(Bits::of(bits.id()), Some(bits));
        let own = u32::from(bits.bytes()) * 8;
        assert_eq!(bits.exportable(0), Ok(false));
        assert_eq!(bits.exportable((own << 16) | 5), Ok(true));
        assert_eq!(bits.exportable(0x410), Ok(false));
        assert_eq!(bits.exportable(2), Err(Refused::Flags));
        assert_eq!(bits.exportable(40 << 16), Err(Refused::Flags));
        assert_eq!(bits.exportable(0x100), Err(Refused::Unmeasured));
    }
    assert_eq!(Bits::of(0x6801), None);
}

#[test]
fn padding_is_removed_as_windows_does() {
    let block = |last: &[u8]| {
        let mut block: Vec<u8> = (0x30..0x40).collect();
        block.truncate(BLOCK.saturating_sub(last.len()));
        block.extend(last);
        block
    };
    let told = |plain: &[u8]| {
        let told = unpadded(plain);
        (told.size, told.written, told.good)
    };
    let two = |last: &[u8]| [&[0; 16], last].concat();
    for (plain, want) in [
        (block(&[0]), (16, 0, false)),
        (block(&[0x11]), (0xFFFF_FFFF, 15, false)),
        (block(&[0x20]), (0xFFFF_FFF0, 0, false)),
        (block(&[7, 2]), (14, 14, false)),
        (block(&[0xFF]), (0xFFFF_FF11, 1, false)),
        (vec![16; 16], (0, 0, true)),
        (two(&block(&[0x11])), (15, 31, false)),
        (two(&[0x51]), (0xFFFF_FFC0, 16, false)),
        ([&[0; 15][..], &[2, 2]].concat(), (15, 15, true)),
    ] {
        assert_eq!(told(&plain), want, "{plain:02x?}");
    }
}

/// 連鎖のしかたの一つ。
fn modes() -> impl Strategy<Value = Mode> {
    prop_oneof![Just(Mode::Cbc), Just(Mode::Ecb), Just(Mode::Cfb)]
}

proptest! {
    #[test]
    fn messages_round_trip(mode in modes(), iv in any::<[u8; BLOCK]>(), message in prop::collection::vec(any::<u8>(), 0..80), cut in 0..6_usize) {
        let mut key = derived(Bits::B256, Hash::Sha1);
        key.set_mode(mode);
        key.set_iv(iv);
        let whole = padded(message.clone());
        prop_assert_eq!(whole.len() % BLOCK, 0);
        prop_assert!(whole.len() > message.len() && whole.len() <= message.len().saturating_add(BLOCK));
        let mut once = whole.clone();
        key.clone().seal(&mut once, true);
        let mut pieces = whole.clone();
        let at = cut.saturating_mul(BLOCK).min(pieces.len());
        let (head, tail) = pieces.split_at_mut(at);
        key.seal(head, false);
        key.seal(tail, true);
        prop_assert_eq!(&pieces, &once);
        prop_assert_eq!((key.mode(), key.iv()), (mode, iv));
        let (head, tail) = pieces.split_at_mut(at);
        key.open(head, false);
        key.open(tail, true);
        prop_assert_eq!(&pieces, &whole);
        let told = unpadded(&pieces);
        prop_assert!(told.good);
        prop_assert_eq!(u32::try_from(message.len()), Ok(told.size));
        prop_assert_eq!(told.written, told.size);
    }
}
