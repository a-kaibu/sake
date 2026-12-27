//! 項目のクラスの判定の性質。

use proptest::prelude::*;

use super::progress_class;
use crate::template::ItemClass;

proptest! {
    /// 名前のクラスは、msctls_progress32 の綴りだけが進み具合の棒。番号のクラスは違う。
    #[test]
    fn only_the_progress_name_is_a_progress_class(name in "[a-z_0-9]{0,20}", exact in any::<bool>()) {
        let name = if exact { "msctls_progress32".to_string() } else { name };
        let class = ItemClass::Named(name.encode_utf16().collect());
        prop_assert_eq!(progress_class(&class), name == "msctls_progress32");
        prop_assert!(!progress_class(&ItemClass::Button));
    }
}
