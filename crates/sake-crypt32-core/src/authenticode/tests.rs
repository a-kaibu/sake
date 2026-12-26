use super::{Checked, check};
use crate::fixture;
use proptest::prelude::*;

/// `bytes` が最後に現れる位置。
fn last_of(file: &[u8], bytes: &[u8]) -> usize {
    file.windows(bytes.len()).rposition(|window| window == bytes).unwrap()
}

fn flipped(at: usize) -> Vec<u8> {
    let mut file = fixture::bytes("SIGNED");
    file[at] ^= 0xff;
    file
}

fn word(file: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_le_bytes(file[at..].first_chunk().copied().unwrap())).unwrap()
}

/// データディレクトリの証明書の表の欄の位置。
fn entry(file: &[u8]) -> usize {
    [24, 96, 32].into_iter().fold(word(file, 0x3c), usize::saturating_add)
}

/// 証明書の表の位置と WIN_CERTIFICATE の長さ。
fn table() -> (usize, usize) {
    let file = fixture::bytes("SIGNED");
    let start = word(&file, entry(&file));
    (start, word(&file, start))
}

fn names(checked: Checked<'_>) -> usize {
    match checked {
        Checked::Chain(chain) => chain.len(),
        other @ (Checked::Unsigned | Checked::UnknownForm | Checked::Unmeasured | Checked::BadDigest | Checked::BadCertificate) => panic!("{other:?}"),
    }
}

#[test]
fn the_fixtures_chain_to_their_roots() {
    assert_eq!(names(check(&fixture::bytes("SIGNED"))), 2);
    assert_eq!(names(check(&fixture::bytes("CHAINED"))), 3);
}

/// 期待は Windows 実機の WinVerifyTrust の戻り値 (0x800B0100・0x80096010・0x80096004・0x800B0003) に対応する。
#[test]
fn changed_files_are_told_apart_as_windows_does() {
    let (start, length) = table();
    assert_eq!(check(&fixture::bytes("PLAIN")), Checked::Unsigned);
    assert_eq!(check(&flipped(0x10)), Checked::BadDigest);
    assert_eq!(check(&flipped(start.saturating_add(length).saturating_sub(16))), Checked::Unsigned);
    let file = fixture::bytes("SIGNED");
    let attribute = last_of(&file, &[0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04]).saturating_add(20);
    assert_eq!(check(&flipped(attribute)), Checked::Unsigned);
    assert_eq!(check(&flipped(last_of(&file, b"test signer"))), Checked::BadCertificate);
    let mut appended = file;
    appended.push(0x41);
    assert_eq!(check(&appended), Checked::Unsigned);
    assert_eq!(check(b"text"), Checked::UnknownForm);
    assert_eq!(check(b""), Checked::UnknownForm);
}

proptest! {
    #[test]
    fn a_change_to_the_image_is_never_accepted(at in 0_usize..2048, mask in 1_u8..=255) {
        let (start, _) = table();
        let mut file = fixture::bytes("SIGNED");
        let original = check(&file) != Checked::Unsigned;
        let entry = entry(&file);
        let checksum = [24, 64].into_iter().fold(word(&file, 0x3c), usize::saturating_add);
        let at = at.checked_rem(start).unwrap();
        prop_assume!(!(checksum..checksum.saturating_add(4)).contains(&at) && !(entry..entry.saturating_add(8)).contains(&at));
        file[at] ^= mask;
        prop_assert!(original);
        prop_assert!(!matches!(check(&file), Checked::Chain(_)));
    }

    #[test]
    fn any_bytes_give_an_answer(mut bytes in proptest::collection::vec(any::<u8>(), 0..300), image in any::<bool>()) {
        if image {
            bytes.splice(0..0, *b"MZ");
        }
        prop_assert!(!matches!(check(&bytes), Checked::Chain(_)));
    }
}
