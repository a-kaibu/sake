//! 頂点の形と宣言の要素の行き来の試験。

use super::{element_count, elements_of, form_of};
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

/// 並びの決まる全ての形は、その要素から同じ並びの形に戻る。
#[test]
fn a_form_and_its_elements_agree() {
    let mut seen = 0u32;
    for low in 0..=0xFFFFu32 {
        for high in [0, 0xFFFF_0000, 0x1B1B_0000] {
            let Some(elements) = elements_of(low | high) else { continue };
            let back = form_of(&elements);
            assert_eq!(elements_of(back), Some(elements), "{low:#x} {high:#x}");
            seen += 1;
        }
    }
    assert!(seen > 10_000);
    assert_eq!(form_of(&[]), 0);
}

proptest! {
    /// 要素は流れ 0 の先頭から、型の大きさだけずつすき間なく並ぶ。
    #[test]
    fn elements_are_packed(fvf in any::<u32>()) {
        let Some(elements) = elements_of(fvf) else { return Ok(()) };
        let mut at = 0u32;
        for [place, form] in elements {
            prop_assert_eq!(place, at << 16);
            let size = match form.to_le_bytes()[0] {
                kind @ 0..=3 => u32::from(kind).saturating_add(1).saturating_mul(4),
                _ => 4,
            };
            at = at.saturating_add(size);
        }
    }

    /// 任意の要素の並びでも、返した形はその並びを作る。
    #[test]
    fn a_returned_form_makes_its_elements(elements in proptest::collection::vec(any::<[u32; 2]>(), 0..6)) {
        let fvf = form_of(&elements);
        prop_assert!(fvf == 0 || elements_of(fvf) == Some(elements));
    }
}

proptest! {
    #[test]
    fn two_words_make_an_element(elements in 0usize..100_000, odd in 0usize..2) {
        let words = elements.saturating_mul(2).saturating_add(odd);
        prop_assert_eq!(element_count(words).map(u64::from), u64::try_from(elements).ok());
    }
}
