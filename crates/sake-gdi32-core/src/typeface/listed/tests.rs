use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{FAMILY_ROWS_932, WIDE_FAMILY_ROWS, listed_wide, measured_wide, rows_of};

proptest! {
    /// 表のどの書体も、呼び戻しへ渡す構造体は決まった大きさで、LOGFONT の名前の前の 7 語で始まる。
    #[test]
    fn every_listed_font_fills_its_structures(index: prop::sample::Index, japanese: bool) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let rows = rows_of(page);
        let listed = &rows[index.index(rows.len())];
        prop_assert_eq!(listed.enum_log_font().len(), 188);
        prop_assert_eq!(listed.metrics().len(), 96);
        let family = &FAMILY_ROWS_932[index.index(FAMILY_ROWS_932.len())];
        prop_assert_eq!(family.enum_log_font().len(), 156);
        prop_assert_eq!(family.metrics().len(), 72);
        let wide = &WIDE_FAMILY_ROWS[index.index(WIDE_FAMILY_ROWS.len())];
        prop_assert_eq!(wide.enum_log_font().len(), 284);
        prop_assert!([60, 76].contains(&wide.metrics().len()));
    }

    /// 測った W の列挙は、番号で引けるものが書体の数だけある。
    #[test]
    fn a_measured_wide_list_has_as_many_fonts_as_it_says(charset: u8, japanese: bool) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let name: Vec<u16> = "ＭＳ ゴシック".encode_utf16().collect();
        if let Some((list, count)) = measured_wide(page, charset, &name) {
            prop_assert!(count == 0 || listed_wide(list, count.saturating_sub(1)).is_some());
            prop_assert!(listed_wide(list, count).is_none());
            if let Some(first) = listed_wide(list, 0) {
                prop_assert_eq!(first.enum_log_font().len(), 348);
                prop_assert_eq!(first.metrics().len(), 100);
            }
        }
    }
}
