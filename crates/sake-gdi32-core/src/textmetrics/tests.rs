//! DC の無い表では NULL の DC が FALSE になることと、機械のフォントの LONG の並び。

use proptest::prelude::*;
use sake_winapi::args::Hdc;
use sake_winapi::guest::Va;

use super::{get_text_metrics_a, get_text_metrics_w, system_longs};
use crate::lettering::tests::asked;
use crate::typeface::system::{Chars, Metrics};

proptest! {
    /// NULL の DC は書かずに FALSE、生きた DC でないハンドルは断る。
    #[test]
    fn the_metric_functions_answer_without_a_dc(live in 1u32..) {
        prop_assert_eq!(asked(live, |lent| get_text_metrics_a(lent, (Hdc(0), Va::new(0)))), Some(0));
        prop_assert_eq!(asked(live, |lent| get_text_metrics_w(lent, (Hdc(0), Va::new(0)))), Some(0));
        prop_assert_eq!(asked(live, |lent| get_text_metrics_a(lent, (Hdc(live), Va::new(0)))), None);
    }

    /// 行間と overhang は 0、縦横比は 96。
    #[test]
    fn the_machine_longs_keep_the_measures(height: i16, average: i16) {
        let metrics = Metrics { height: height.into(), ascent: 0, descent: 0, internal: 0, external: 0, average: average.into(), maximum: 0, weight: 400, chars: Chars::Measured([0; 4]), pitch_and_family: 0, italic: 0, charset: 0 };
        let longs = system_longs(&metrics);
        prop_assert_eq!([longs[0], longs[4], longs[5], longs[7]], [i64::from(height), 0, i64::from(average), 400]);
        prop_assert_eq!([longs[8], longs[9], longs[10]], [0, 96, 96]);
    }
}
