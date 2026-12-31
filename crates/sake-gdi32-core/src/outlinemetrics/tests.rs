//! DC の無い表での答え。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::guest::Va;

use super::{get_outline_text_metrics_a, get_outline_text_metrics_w};
use crate::lettering::tests::asked;

proptest! {
    /// DC の無い表では、ANSI の NULL の DC は FALSE、他の DC と Unicode の関数は断る。
    #[test]
    fn a_dc_is_needed_for_the_outline_metrics(dc: u32, size: u32) {
        let arguments = (Hdc(dc), DataLength(size), Va::new(0));
        prop_assert_eq!(asked(dc, |lent| get_outline_text_metrics_a(lent, arguments)), (dc == 0).then_some(0));
        prop_assert_eq!(asked(dc, |lent| get_outline_text_metrics_w(lent, arguments)), None);
    }
}
