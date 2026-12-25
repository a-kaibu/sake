//! 行の位置の試験。期待する値は Windows 実機 (guest/dwlines.golden・dwspacing.golden) の出力から写した。

use super::{Across, Pitch, Rise, bounds, left_of, rows, top_of};
use proptest::prelude::*;

/// guest/dwspacing.golden の、MS ゴシックの大きさ 16 の行の間隔。
#[test]
fn rows_follow_the_measured_spacing() {
    let rise = Rise { ascent: 13.75, descent: 2.25 };
    let taller = Rise { ascent: 20.625, descent: 3.375 };
    let spacing = |method, height: f32, baseline: f32, leading: f32| Pitch { method, height, baseline, leading };
    let shown = |rises: &[Rise], spacing, limit| rows(rises, spacing, limit).iter().map(|row| (row.height, row.baseline, row.before, row.after, row.shown)).collect::<Vec<_>>();
    assert_eq!(shown(&[rise, rise.with(taller)], spacing(0, 0.0, 0.0, 0.0), None), [(16.0, 13.75, 0.0, 0.0, true), (24.0, 20.625, 0.0, 0.0, true)]);
    assert_eq!(shown(&[rise], spacing(1, 30.0, 20.0, 0.5), None), [(30.0, 20.0, 0.0, 0.0, true)]);
    assert_eq!(shown(&[rise], spacing(2, 0.5, 0.75, 0.5), None), [(8.0, 8.031_25, -2.281_25, -2.281_25, true)]);
    // 前に置く割合が半分でないと、前と後ろの余りは違う。
    assert_eq!(shown(&[rise], spacing(2, 2.0, 1.0, 0.25), None), [(32.0, 17.75, 4.0, 12.0, true)]);
    // 下の端が全体の高さにちょうど届く行は見える。
    assert_eq!(shown(&[rise, rise], spacing(0, 0.0, 0.0, 0.0), Some(32.0)).iter().filter(|row| row.4).count(), 2);
    let hidden = (0.0, 0.0, 0.0, 0.0, false);
    assert_eq!(shown(&[taller, rise, rise], spacing(0, 0.0, 0.0, 0.0), Some(20.0)), [(24.0, 20.625, 0.0, 0.0, true), hidden, hidden]);
}

/// guest/dwlines.golden の aligned の、幅 50 の箱の中の幅 40 と空白 8 の行。右から読む両端揃えの広がらない行は右に揃う (guest/dwseams.golden の gaps=3)。
#[test]
fn lines_are_aligned_in_the_box() {
    let lefts = |backward| [0, 1, 2, 3].map(|alignment| left_of((40.0, 48.0), 50.0, alignment, backward));
    assert_eq!(lefts(false), [0.0, 10.0, 5.0, 0.0]);
    assert_eq!(lefts(true), [2.0, -8.0, -3.0, 2.0]);
    assert_eq!([0, 1, 2].map(|alignment| top_of(48.0, 100.0, alignment)), [0.0, 52.0, 26.0]);
    let most = bounds(&[Across { left: -0.0, width: 40.0, whole: 48.0 }, Across { left: 3.0, width: 44.0, whole: 44.0 }]);
    assert_eq!((most.left.to_bits(), most.width, most.whole), (0x8000_0000, 44.0, 48.0));
    // 初めに揃う行の 0 は -0、余りを分けた 0 は +0 (guest/dwinline.golden の tall 2)。
    assert_eq!(left_of((40.0, 40.0), 40.0, 0, false).to_bits(), 0x8000_0000);
    assert_eq!(left_of((40.0, 40.0), 40.0, 1, false).to_bits(), 0);
}

fn rise() -> impl Strategy<Value = Rise> {
    (0.0_f32..200.0, 0.0_f32..100.0).prop_map(|(ascent, descent)| Rise { ascent, descent })
}

fn pitch() -> impl Strategy<Value = Pitch> {
    (0_u32..3, 0.0_f32..3.0, 0.0_f32..3.0, 0.0_f32..1.0).prop_map(|(method, height, baseline, leading)| Pitch { method, height, baseline, leading })
}

fn across() -> impl Strategy<Value = Across> {
    (-100.0_f32..100.0, 0.0_f32..100.0, 0.0_f32..20.0).prop_map(|(left, width, trailing)| Across { left, width, whole: width + trailing })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn hidden_rows_come_after_the_shown_ones(rises in proptest::collection::vec(rise(), 1..12), pitch in pitch(), limit in proptest::option::of(0.0_f32..600.0)) {
        let made = rows(&rises, pitch, limit);
        prop_assert_eq!(made.len(), rises.len());
        prop_assert!(made.first().is_some_and(|row| row.shown));
        prop_assert!(made.is_sorted_by_key(|row| !row.shown));
        prop_assert!(limit.is_some() || made.iter().all(|row| row.shown));
    }

    #[test]
    fn a_centered_line_leaves_the_same_room_on_both_sides(width in 0.0_f32..500.0, side in 0.0_f32..500.0) {
        let left = left_of((width, width), side, 2, false);
        prop_assert!(((side - width - left) - left).abs() <= 0.001);
        prop_assert_eq!(left_of((width, width), side, 2, true).to_bits(), left.to_bits());
    }

    #[test]
    fn the_bounds_hold_every_line(lines in proptest::collection::vec(across(), 1..12)) {
        let most = bounds(&lines);
        for line in &lines {
            prop_assert!(most.left <= line.left && most.width >= line.width && most.whole >= line.whole);
        }
    }
}
