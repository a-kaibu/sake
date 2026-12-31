//! ASCII の族の名前と、DC の無い表での答え。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::guest::Va;

use super::{ascii_face, get_text_face_a};
use crate::lettering::tests::asked;

proptest! {
    /// NUL の前の ASCII の字はそのままのバイトになる。
    #[test]
    fn an_ascii_family_keeps_its_bytes(name in "[ -~]{0,12}") {
        let family: Vec<u16> = name.encode_utf16().chain([0, 0x3042]).collect();
        prop_assert_eq!(ascii_face(&family), Some(name.into_bytes()));
    }

    /// NULL の DC は 0、生きた DC でないハンドルは断る。
    #[test]
    fn the_face_function_answers_without_a_dc(live in 1u32..) {
        prop_assert_eq!(asked(live, |lent| get_text_face_a(lent, (Hdc(0), DataLength(8), Va::new(0)))), Some(0));
        prop_assert_eq!(asked(live, |lent| get_text_face_a(lent, (Hdc(live), DataLength(8), Va::new(0)))), None);
    }
}
