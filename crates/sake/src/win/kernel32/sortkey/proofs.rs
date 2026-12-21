//! 並べ方のキー (`sort_key`・`compare_keys`) の、全ての一文字・二文字の列と両方の地域についての性質。重みの値と Windows 実機との照合は
//! guest/sortkey.c と guest/trialmisc.c の縦断試験 (CompareStringA・lstrcmpiA・LCMapStringA は同じキーを使う)。

use super::{Weight, compare_full_keys, sort_key, weight};
use crate::run::CodePage;

fn any_code_page() -> CodePage {
    if kani::any() { CodePage::Japanese } else { CodePage::Western }
}

/// ASCII の大文字を小文字にする。
fn lower(byte: u8) -> u8 {
    if byte.is_ascii_uppercase() { byte | 0x20 } else { byte }
}

#[kani::proof]
#[kani::unwind(12)]
fn sort_key_shape_and_case() {
    let text: [u8; 1] = kani::any();
    let code_page = any_code_page();
    let key = sort_key(&text, false, code_page);
    let measured = text.iter().all(|&byte| byte != 0 && byte < 0x80);
    assert_eq!(key.is_some(), measured);
    if let Some(key) = key {
        // 終わりは 00、主の重みの後に区切りが 4 つ。
        assert_eq!(key.last(), Some(&0));
        assert!(key.iter().filter(|&&byte| byte == 1).count() >= 4);
        // NORM_IGNORECASE のキーは大文字を小文字にした列のキーと同じ。
        let folded = [lower(text[0])];
        assert_eq!(sort_key(&text, true, code_page), sort_key(&folded, true, code_page));
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn sort_order_follows_primary_weights() {
    // 主の重みだけの一文字どうしは、主の重みの順に並ぶ。
    let (first, second): (u8, u8) = (kani::any(), kani::any());
    let code_page = any_code_page();
    if let (Weight::Primary(a), Weight::Primary(b)) = (weight(first & 0x7F, code_page), weight(second & 0x7F, code_page)) {
        assert_eq!(compare_full_keys(&[first & 0x7F], &[second & 0x7F], true, code_page), Some(a.cmp(&b)));
    }
    // 大文字の重みは小文字と同じ主の重みを持つ。
    let byte: u8 = kani::any();
    kani::assume(byte.is_ascii_uppercase());
    match (weight(byte, code_page), weight(byte | 0x20, code_page)) {
        (Weight::Upper(upper), Weight::Primary(lower)) => assert_eq!(upper, lower),
        _ => panic!("大文字の重みの形が違う"),
    }
}

/// 932 の文字の問う順の番号は 0 から 11347 の重ならない番号で、932 の文字でない値は番号を持たない。
#[kani::proof]
#[kani::unwind(2)]
fn kernel_sort_ordinal_932() {
    use super::primary::ordinal;
    let (code, other): (u16, u16) = (kani::any(), kani::any());
    let [lead, trail] = code.to_be_bytes();
    let single = lead == 0 && matches!(trail, 0x80 | 0xA0..=0xDF | 0xFD..=0xFF);
    let double = matches!(lead, 0x81..=0x9F | 0xE0..=0xFC) && matches!(trail, 0x40..=0x7E | 0x80..=0xFC);
    match ordinal(code) {
        Some(at) => {
            assert!(single || double);
            assert!(at < 68 + 60 * 188);
            assert!(single == (at < 68));
            if code != other {
                assert_ne!(ordinal(other), Some(at));
            }
        }
        None => assert!(!single && !double),
    }
}

/// 主の重みの列の順: 分かる範囲で違えばその順、切れていない短い方が先、他は決めない。入れ替えると逆の順。
#[kani::proof]
#[kani::unwind(4)]
fn kernel_sort_primary_order() {
    use super::primary::order;
    let first: [u8; 2] = [kani::any(), kani::any()];
    let second: [u8; 2] = [kani::any(), kani::any()];
    let (first_len, second_len): (usize, usize) = (kani::any(), kani::any());
    kani::assume(first_len <= 2 && second_len <= 2);
    let (first_cut, second_cut): (bool, bool) = (kani::any(), kani::any());
    let a = &first[..first_len];
    let b = &second[..second_len];
    let got = order(a, first_cut, b, second_cut);
    assert_eq!(got.map(core::cmp::Ordering::reverse), order(b, second_cut, a, first_cut));
    if !first_cut && !second_cut && a != b {
        assert_eq!(got, Some(a.cmp(b)));
    }
    if a == b {
        assert_eq!(got, None);
    }
}
