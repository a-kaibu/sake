use proptest::prelude::*;
use sake_kernel32_core::codepage::{self, CodePage};

use super::narrow;

/// 任意のコードページ。
fn page() -> impl Strategy<Value = CodePage> {
    prop::sample::select(vec![CodePage::Western, CodePage::Japanese])
}

proptest! {
    /// ANSI にできた文字列は、戻すと同じ単位になる。置き換えや最も近い文字にしかならないものはできない。
    #[test]
    fn a_converted_name_converts_back(units in prop::collection::vec(any::<u16>(), 0..24), page in page()) {
        if let Some(bytes) = narrow(&units, page) {
            prop_assert_eq!(codepage::wide(&bytes, page), Some(units));
        } else {
            let back = codepage::ansi(&units, page).and_then(|bytes| codepage::wide(&bytes, page));
            prop_assert_ne!(back, Some(units));
        }
    }
}
