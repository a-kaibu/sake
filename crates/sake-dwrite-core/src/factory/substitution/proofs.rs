//! 数字の置き換えの方法の性質。

use super::{Method, method_of};

/// 五つの方法だけがあり、NLS に尋ねるかと名前の形を見るかが分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_substitution_methods() {
    let number: u32 = kani::any();
    let expected = match number {
        2 => Some(Method::Keep),
        0 | 3 => Some(Method::Culture),
        1 | 4 => Some(Method::Script),
        _ => None,
    };
    assert_eq!(method_of(number), expected);
}
