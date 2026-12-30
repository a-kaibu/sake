//! 項目の属性の答えの証明。

use super::{Mask, S_FALSE, S_OK, answer};

/// どの属性と問う印でも、答える印は問うた印の内で、問うた印が全て立つときだけ S_OK。
#[kani::proof]
fn item_attribute_answer() {
    let (full, mask): (u32, u32) = (kani::any(), kani::any());
    let (result, found) = answer(full, Mask(mask));
    assert!(found & !mask == 0);
    assert!(if found == mask { result == S_OK } else { result == S_FALSE });
}
