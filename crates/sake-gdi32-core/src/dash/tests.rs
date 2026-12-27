//! ペンの破線の性質。

use super::{ChosenPen, Phase, dash_lit, dash_pattern, lit_after};
use sake_raster::gdi::styled::UserRuns;
use proptest::prelude::*;

fn phase() -> impl Strategy<Value = Phase> {
    prop_oneof![Just(Phase::Afresh), Just(Phase::Framed), Just(Phase::Onward)]
}

/// 帯の長さを一画素ずつに広げた、模様の一周期。
fn unrolled(pattern: &[u64]) -> Vec<bool> {
    pattern.iter().enumerate().flat_map(|(at, &run)| (0..run).map(move |_| at % 2 == 0)).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 灯るかは、一周期を一画素ずつに広げた並びの位相番目と同じ。模様が無ければ常に灯る。
    #[test]
    fn lit_pixels_follow_the_unrolled_pattern(pattern in proptest::collection::vec(0u64..20, 0..7), at in prop_oneof![0u32..100, any::<u32>()]) {
        let line = unrolled(&pattern);
        let expected = usize::try_from(at).ok().and_then(|at| at.checked_rem(line.len())).and_then(|at| line.get(at).copied()).unwrap_or(true);
        prop_assert_eq!(dash_lit(&pattern, at), expected);
    }

    /// 模様は点灯と消灯の組が揃った空でない帯か、実線の空。利用者の模様は、渡した長さを 3 倍して並べたもので、奇数個なら二回並べる。
    #[test]
    fn patterns_pair_every_lit_run_with_a_dark_one(style in prop_oneof![4 => 0u32..10, 1 => any::<u32>()], given in proptest::collection::vec(1u32..1000, 1..=16)) {
        let user = UserRuns::new(&given).unwrap();
        let pattern = dash_pattern(style, &user);
        prop_assert_eq!(pattern.len() % 2, 0);
        prop_assert_eq!(pattern.is_empty(), !matches!(style, 1..=4 | 7 | 8));
        prop_assert!(pattern.iter().all(|run| *run > 0));
        prop_assert!(dash_lit(&pattern, 0));
        if style == 7 {
            let turns = if given.len() % 2 == 1 { 2 } else { 1 };
            prop_assert_eq!(pattern, given.iter().map(|run| u64::from(run.saturating_mul(3))).collect::<Vec<_>>().repeat(turns));
        }
    }

    /// 同じペンで続けて引く線は、始め直してからの画素の総数が位相になる。
    #[test]
    fn a_line_drawn_onward_continues_after_the_pixels_drawn(first in 0u32..1000, more in proptest::collection::vec(0u32..1000, 1..8)) {
        let mut pen = ChosenPen::new(1u8);
        pen.apply();
        let mut drawn = first;
        prop_assert_eq!(pen.advance(Phase::Afresh, first), 0);
        for count in more {
            prop_assert_eq!(pen.advance(Phase::Onward, count), drawn);
            drawn = drawn.saturating_add(count);
        }
    }

    /// MoveToEx の後は、間に Framed の図形を幾つ引いても、続ける線は 0 から始まる。
    #[test]
    fn a_move_restarts_the_next_onward_line(before in (phase(), 0u32..1000), framed in proptest::collection::vec(0u32..1000, 0..4)) {
        let mut pen = ChosenPen::new(1u8);
        pen.advance(before.0, before.1);
        pen.restart();
        for count in framed {
            prop_assert_eq!(pen.advance(Phase::Framed, count), 0);
        }
        prop_assert_eq!(pen.advance(Phase::Onward, 1), 0);
    }

    /// 別のペンを描画に使うと位相は 0 に戻る。選び直しただけで使わなければ、前の位相が残る。
    #[test]
    fn only_drawing_with_another_pen_resets_the_phase(count in 1u32..1000, used in any::<bool>()) {
        let mut pen = ChosenPen::new(1u8);
        pen.apply();
        pen.advance(Phase::Afresh, count);
        pen = pen.chosen(2);
        prop_assert_eq!(pen.handle(), 2);
        if used {
            pen.apply();
        }
        pen = pen.chosen(1);
        pen.apply();
        prop_assert_eq!(pen.advance(Phase::Onward, 1), if used { 0 } else { count });
    }
}

/// 測った模様 (PS_DASH・PS_DOT・PS_DASHDOT・PS_DASHDOTDOT・PS_USERSTYLE・PS_ALTERNATE) と、破線でない形。
#[test]
fn each_style_has_its_measured_pattern() {
    let user = UserRuns::new(&[1, 2, 3]).unwrap();
    let measured: [&[u64]; 10] = [&[], &[18, 6], &[3, 3], &[9, 6, 3, 6], &[9, 3, 3, 3, 3, 3], &[], &[], &[3, 6, 9, 3, 6, 9], &[1, 1], &[]];
    for (style, pattern) in (0u32..).zip(measured) {
        assert_eq!(dash_pattern(style, &user), pattern);
    }
}

proptest! {
    /// 位相の先の画素は、位相を足した位置の画素と同じ。
    #[test]
    fn a_later_pixel_is_lit_as_the_advanced_phase(style in 0u32..9, start in 0u32..10_000, index in 0usize..10_000) {
        let pattern = dash_pattern(style, &UserRuns::NONE);
        prop_assert_eq!(lit_after(&pattern, start, index), dash_lit(&pattern, start.saturating_add(u32::try_from(index).unwrap())));
    }
}
