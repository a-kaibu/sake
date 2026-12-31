//! 空の文字列と、DC の無い表での答え。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Extent, Hdc};
use sake_winapi::guest::{Guest, Va};

use super::{Lettered, get_text_extent_ex_point_w, get_text_extent_point32_w};
use crate::lettering::tests::Bare;
use crate::testing::Placed;

/// 書く先。
const OUT: u32 = 0x1000;

proptest! {
    /// 空の文字列は DC でないハンドルでも (0, 0) を書いて TRUE。NULL の DC の GetTextExtentExPointW は書かずに FALSE。
    #[test]
    fn an_empty_string_measures_to_nothing(dc: u32) {
        let (mut fonts, mut memory) = (Bare(dc), Placed((OUT..).zip([0xAA; 8]).collect()));
        let lent = Lettered { fonts: &mut fonts, guest: Guest::sole(&mut memory), code_page: CodePage::Western };
        prop_assert_eq!(get_text_extent_point32_w(lent, (Hdc(dc), Va::new(0), DataLength(0), Va::new(OUT))).map(|answer| answer.value).ok(), Some(1));
        prop_assert!(memory.0.values().all(|byte| *byte == 0));
        let lent = Lettered { fonts: &mut fonts, guest: Guest::sole(&mut memory), code_page: CodePage::Western };
        let extended = get_text_extent_ex_point_w(lent, (Hdc(dc), Va::new(0), DataLength(0), Extent(0), Va::new(0), Va::new(0), Va::new(OUT)));
        prop_assert_eq!(extended.map(|answer| answer.value).ok(), Some(u32::from(dc != 0)));
    }
}
