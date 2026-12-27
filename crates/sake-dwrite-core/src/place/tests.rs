//! 行の位置の試験。期待する値は Windows 実機 (guest/dwlines.golden・dwspacing.golden) の出力から写した。

use super::{Across, Depth, Pitch, Rise, Room, bounds, left_of, parts, rows, spaced, top_of};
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

    #[test]
    fn only_the_line_on_the_bottom_edge_crosses(heights in proptest::collection::vec(1_u16..50, 1..12), tall in 1_u16..300) {
        let mut depth = Depth::new(f32::from(tall), true);
        let mut loose = Depth::new(f32::from(tall), false);
        let mut crossed = Vec::new();
        for (index, height) in heights.iter().enumerate() {
            crossed.push(depth.crosses(f32::from(*height), index == 0));
            prop_assert!(!loose.crosses(f32::from(*height), index == 0));
        }
        let total: u32 = heights.iter().map(|height| u32::from(*height)).sum();
        prop_assert_eq!(crossed.iter().filter(|crossed| **crossed).count(), usize::from(total >= u32::from(tall)));
    }

    #[test]
    fn parts_follow_one_another(counts in proptest::collection::vec(0_usize..9, 0..12)) {
        let made = parts(counts.iter().copied());
        prop_assert_eq!(made.len(), counts.len());
        prop_assert_eq!(made.iter().map(ExactSizeIterator::len).collect::<Vec<_>>(), counts);
        prop_assert!(made.first().is_none_or(|first| first.start == 0));
        prop_assert!(made.windows(2).all(|pair| pair.first().map(|before| before.end) == pair.last().map(|after| after.start)));
    }

    #[test]
    fn the_sign_takes_its_width_out_of_the_box(side in 0_u16..2000, sign in proptest::option::of(0_u16..100), width in 0_u16..2000) {
        let room = Room { side: f32::from(side), sign: sign.map(f32::from) };
        let taken = f32::from(sign.unwrap_or(0));
        prop_assert_eq!((room.left() + taken).to_bits(), f32::from(side).to_bits());
        prop_assert_eq!((room.signed(room.left())).to_bits(), f32::from(side).to_bits());
        prop_assert_eq!((room.slack(f32::from(width)) + f32::from(width)).to_bits(), f32::from(side).to_bits());
    }

    #[test]
    fn an_object_stands_on_its_baseline(height in 0_u16..500, baseline in 0_u16..500, width in 0_u16..500) {
        let rise = Rise::standing([f32::from(width), f32::from(height), f32::from(baseline), 0.0]);
        prop_assert_eq!(rise.ascent.to_bits(), f32::from(baseline).to_bits());
        prop_assert_eq!((rise.ascent + rise.descent).to_bits(), f32::from(height).to_bits());
    }

    #[test]
    fn the_default_spacing_keeps_the_rise_of_the_face(ascent in 0.0_f32..1000.0, descent in 0.0_f32..1000.0, height in 0.0_f32..1000.0) {
        let row = spaced(Rise { ascent, descent }, Pitch { method: 0, height, baseline: height, leading: 0.5 });
        prop_assert_eq!([row.height, row.baseline, row.before, row.after].map(f32::to_bits), [ascent + descent, ascent, 0.0, 0.0].map(f32::to_bits));
    }

    #[test]
    fn a_near_alignment_is_at_the_top(height in 0.0_f32..1000.0, side in 0.0_f32..1000.0) {
        prop_assert_eq!(top_of(height, side, 0).to_bits(), 0.0_f32.to_bits());
    }
}
