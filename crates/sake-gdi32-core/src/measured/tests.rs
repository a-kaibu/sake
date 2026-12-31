//! DC の無い表では、測ったフォントを引けない。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{find, selected};
use crate::lettering::tests::Bare;
use crate::logfont::Font;

proptest! {
    /// DC でないハンドルは測ったフォントを持たない。
    #[test]
    fn a_dc_less_table_selects_no_measured_font(live: u32, dc: u32) {
        prop_assert!(selected(&Bare(live), dc, CodePage::Western).is_none());
    }

    /// 高さも名前も無い論理フォントは、測ったフォントではない。
    #[test]
    fn an_empty_logfont_is_not_measured(japanese: bool) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        prop_assert!(find(&Font::from_logfont(&[0; 60]), page).is_none());
    }
}
