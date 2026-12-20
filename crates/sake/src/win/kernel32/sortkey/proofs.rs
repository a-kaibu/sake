//! 並べ方のキー (`sort_key`・`compare_keys`) の、全ての一文字・二文字の列と両方の地域についての性質。重みの値と Windows 実機との照合は
//! guest/sortkey.c と guest/trialmisc.c の縦断試験 (CompareStringA・lstrcmpiA・LCMapStringA は同じキーを使う)。

use super::{EXTRA_END, EXTRA_MARK, HIRAGANA, Kana, KanaSize, NORMAL_KANA, Script, Voicing, Weight, compare_keys, kana_extra, sort_key, weight};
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
        assert_eq!(compare_keys(&[first & 0x7F], &[second & 0x7F], true, code_page), Some(a.cmp(&b)));
    }
    // 大文字の重みは小文字と同じ主の重みを持つ。
    let byte: u8 = kani::any();
    kani::assume(byte.is_ascii_uppercase());
    match (weight(byte, code_page), weight(byte | 0x20, code_page)) {
        (Weight::Upper(upper), Weight::Primary(lower)) => assert_eq!(upper, lower),
        _ => panic!("大文字の重みの形が違う"),
    }
}

fn any_kana() -> Kana {
    Kana {
        primary: kani::any(),
        voicing: if kani::any() { Voicing::Voiced } else { Voicing::Plain },
        size: if kani::any() { KanaSize::Small } else { KanaSize::Normal },
        script: if kani::any() { Script::Katakana } else { Script::Hiragana },
    }
}

/// かなの余りの重みは、かなが無ければ空、あれば区切りの FF がちょうど三つで「大きさ (終わりは C6 でない)、FF、02、種類
/// (終わりは E4 でない)、FF、FF」。普通の大きさのひらがなだけなら FF 02 FF FF (guest/sortkeyja.ja-golden のし・た)。
#[kani::proof]
#[kani::unwind(10)]
fn kana_extra_shape() {
    let kanas = [any_kana(), any_kana()];
    let count: usize = kani::any();
    kani::assume(count <= kanas.len());
    let Some(kanas) = kanas.get(..count) else { return };
    let extra = kana_extra(kanas);
    if kanas.is_empty() {
        assert!(extra.is_empty());
        return;
    }
    assert_eq!(extra.iter().filter(|&&byte| byte == EXTRA_END).count(), 3);
    assert!(extra.ends_with(&[EXTRA_END, EXTRA_END]));
    let Some(first_end) = extra.iter().position(|&byte| byte == EXTRA_END) else { panic!("FF が無い") };
    assert!(first_end <= kanas.len());
    assert!(first_end == 0 || extra.get(first_end - 1) != Some(&NORMAL_KANA));
    assert_eq!(extra.get(first_end + 1), Some(&EXTRA_MARK));
    let scripts_end = extra.len() - 2;
    assert!(scripts_end - (first_end + 2) <= kanas.len());
    assert!(scripts_end == first_end + 2 || extra.get(scripts_end - 1) != Some(&HIRAGANA));
    if kanas.iter().all(|kana| kana.size == KanaSize::Normal && kana.script == Script::Hiragana) {
        assert_eq!(extra, [EXTRA_END, EXTRA_MARK, EXTRA_END, EXTRA_END]);
    }
}
