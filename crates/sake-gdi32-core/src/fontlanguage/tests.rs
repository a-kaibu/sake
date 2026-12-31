//! DC の無い表では GCP_ERROR になる。

use proptest::prelude::*;
use sake_winapi::args::Hdc;

use super::{GCP_ERROR, get_font_language_info};
use crate::lettering::tests::asked;

proptest! {
    /// DC でないハンドルは GCP_ERROR。
    #[test]
    fn a_handle_that_is_no_dc_has_no_marks(live in 1u32..) {
        prop_assert_eq!(asked(live, |lent| get_font_language_info(lent, (Hdc(live),))), Some(GCP_ERROR));
    }
}
