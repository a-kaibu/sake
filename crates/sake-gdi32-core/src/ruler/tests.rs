//! DC の無い表では測れないことと、MS ゴシックの ASCII の幅。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{cell, code_of, default_height, is_measured_letter, letter, size, stock, system_advance, system_codes};
use crate::lettering::tests::Bare;
use crate::logfont::Font;
use crate::typeface::system::tests::msgothic;
use crate::typeface::system::{Asked, find};
use crate::typeface::tests::logical;

use crate::textmetrics::line_cell;

proptest! {
    /// DC でないハンドルは測れない。
    #[test]
    fn the_measures_of_a_dc_less_table_are_refused(dc: u32, unit: u16) {
        let fonts = Bare(dc);
        prop_assert!(cell(&fonts, dc).is_err());
        prop_assert!(line_cell(&fonts, dc).is_err());
        prop_assert!(letter(&fonts, dc, CodePage::Western, unit).is_err());
        prop_assert!(size(&fonts, dc, b"a").is_err());
    }

    /// 半角カナは測った文字で、ASCII は CP932 の二バイトでも半角カナでもない。
    #[test]
    fn half_width_kana_are_measured(kana in 0xFF61u16..=0xFF9F, ascii in 0x20u16..0x7F) {
        prop_assert!(is_measured_letter(kana));
        prop_assert!(!is_measured_letter(ascii));
    }

    /// 既定のフォントの幅は文字ごとに一つで、高さはコードページで決まる。
    #[test]
    fn the_stock_widths_match_the_count(text in "[ -~]{0,8}") {
        let letters: Vec<u16> = text.encode_utf16().collect();
        let (height, widths) = stock(CodePage::Japanese, &letters).unwrap();
        prop_assert_eq!((height, widths.len()), (default_height(CodePage::Japanese), letters.len()));
    }

    /// 932 のプロセスの高さは 18、1252 のプロセスは 16。
    #[test]
    fn the_stock_heights_follow_the_code_page(japanese: bool) {
        let (page, height) = if japanese { (CodePage::Japanese, 18) } else { (CodePage::Western, 16) };
        prop_assert_eq!(default_height(page), height);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// MS ゴシックの ASCII は自分の番号のまま、送り幅は高さの半分。制御文字は断る。
    #[test]
    fn a_japanese_face_codes_ascii_as_itself(byte in b'!'..=b'~') {
        let files = msgothic();
        let face = find(&files, b"MS Gothic", Asked { charset: 0, pitch_and_family: 0, weight: 0, italic: false }, CodePage::Japanese).unwrap();
        let font: Font = logical(-16);
        prop_assert_eq!(code_of(&files, face, &font, byte).ok(), Some(u32::from(byte)));
        prop_assert_eq!(system_advance(&files, face, &font, u32::from(byte)).ok(), Some(8));
        prop_assert_eq!(system_codes(&files, face, &font, &[byte, byte]).ok(), Some(vec![u32::from(byte); 2]));
        prop_assert!(system_codes(&files, face, &font, &[byte, b'\n']).is_err());
    }
}
