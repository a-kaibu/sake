//! 頂点の形と宣言の要素の行き来の試験。

use super::{elements_of, form_of};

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
