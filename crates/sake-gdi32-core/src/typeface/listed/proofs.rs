//! 書体の列挙の名前の照合の証明。

use super::name_matches;

/// 書体の列挙の名前の照合: 両方 NULL、または ASCII の大文字と小文字を除いて同じ 2 バイトまでの名前だけが合う。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_font_name_matches() {
    let known: [u8; 2] = kani::any();
    let asked: [u8; 2] = kani::any();
    let known_len: usize = kani::any();
    let asked_len: usize = kani::any();
    kani::assume(known_len <= 2 && asked_len <= 2);
    let known = &known[..known_len];
    let asked = &asked[..asked_len];
    let fold = |byte: u8| if byte.is_ascii_uppercase() { byte + 32 } else { byte };
    let same = known_len == asked_len && known.iter().zip(asked).all(|(a, b)| fold(*a) == fold(*b));
    assert_eq!(name_matches(Some(known), Some(asked)), same);
    assert!(name_matches(None, None));
    assert!(!name_matches(None, Some(asked)));
    assert!(!name_matches(Some(known), None));
}
