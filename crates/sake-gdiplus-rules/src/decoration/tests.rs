//! 下線と打ち消し線の計算の試験。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::{LaidRun, Mark, Metric, mark, ruled, settled_at, snapped, thickness};

/// MS Gothic の下線 (em 256) は、基線の下 17 で太さ 19。
#[test]
fn an_underline_goes_below_the_baseline() {
    let metric = Metric { above: -17, thickness: 19 };
    assert_eq!(mark(true, metric), Some(Mark { down: 17, width: 19 }));
    assert_eq!(mark(false, metric), None);
}

#[test]
fn a_line_is_at_least_one_pixel_thick() {
    assert_eq!(thickness(Real::of(0.2)), Real::ONE);
    assert_eq!(thickness(Real::of(2.5)), Real::from_int(3));
}

#[test]
fn a_position_is_floored_to_sixteenths_first() {
    // 0.62 画素は 9/16 に切り捨てるので、1/4 画素では 2 (そのまま丸めると 2.48)。
    assert_eq!(settled_at(Real::of(0.62), 4), 2);
    assert_eq!(settled_at(Real::of(0.63), 4), 3);
}

#[test]
fn a_blank_line_is_not_ruled() {
    assert_eq!(ruled([true, true].into_iter()), 0);
    assert_eq!(ruled([true, false, true, false, true].into_iter()), 4);
}

#[test]
fn only_the_last_run_ends_at_the_fitted_width() {
    let run = LaidRun { last: true, letters: 2, from: Real::from_int(10), measured: Real::from_int(30), fitted: Some(Real::from_int(18)) };
    assert_eq!(run.ends(), Some([Real::from_int(10), Real::from_int(28)]));
    assert_eq!(LaidRun { fitted: None, ..run }.ends(), None);
    let measured = Some([Real::from_int(10), Real::from_int(30)]);
    assert_eq!(LaidRun { last: false, ..run }.ends(), measured);
    assert_eq!(LaidRun { letters: 1, ..run }.ends(), measured);
}

proptest! {
    /// 合わせた基線は、画素の境から em の 1/4096 と丸めの誤差より遠くない。
    #[test]
    fn a_snapped_baseline_is_on_a_pixel(base in -4000.0_f32..4000.0, em in 8.0_f32..64.0) {
        let y = f32::from_bits(snapped(Real::of(base), Real::of(em)).bits());
        prop_assert!((y - y.round()).abs() <= em / 4096.0 + 0.001, "{y}");
    }

    /// 線の終わりは、空白でない字のすぐ後ろで、後ろは全て空白。
    #[test]
    fn a_rule_stops_after_the_last_ink(blanks in prop::collection::vec(any::<bool>(), 0..40)) {
        let stop = ruled(blanks.iter().copied());
        prop_assert!(blanks.iter().skip(stop).all(|blank| *blank));
        prop_assert!(stop == 0 || blanks.get(stop.wrapping_sub(1)) == Some(&false));
    }
}
