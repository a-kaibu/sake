//! 28.4 の化粧線の性質。画素の式を写さず、整数の端点の線の数え方、平行移動、線の上の点を細かく刻んだ数え方と比べる。

use super::{Segment, cosmetic, path, spots};
use proptest::prelude::*;

/// 28.4 の座標 (画素の中の端数と境を含む)。
fn coordinate() -> impl Strategy<Value = i64> {
    prop_oneof![3 => -200i64..200, 1 => (-12i64..12).prop_map(|n| n.saturating_mul(8))]
}

fn segment() -> impl Strategy<Value = Segment> {
    (coordinate(), coordinate(), coordinate(), coordinate()).prop_map(|(ax, ay, bx, by)| Segment { from: (ax, ay), to: (bx, by) })
}

/// 画素の中心の菱形 (中心からの |x|+|y| が `reach` 未満) に入る、線を 512 に刻んだ点があるか。
fn sampled(Segment { from, to }: Segment, (x, y): (i64, i64), reach: i64) -> bool {
    const STEPS: i64 = 512;
    let (cx, cy) = (x.saturating_mul(16 * STEPS), y.saturating_mul(16 * STEPS));
    (0..=STEPS).any(|k| {
        let at = |a: i64, b: i64| a.saturating_mul(STEPS.saturating_sub(k)).saturating_add(b.saturating_mul(k));
        at(from.0, to.0).saturating_sub(cx).saturating_abs().saturating_add(at(from.1, to.1).saturating_sub(cy).saturating_abs()) < reach.saturating_mul(STEPS)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 端点が画素の中心なら、主な向きに一つずつ、始点を含み終点を含まない順に灯し、直線から従う向きに半画素以内。
    #[test]
    fn lines_between_pixel_centers_step_once_along_the_major_axis(from in (-20i64..20, -20i64..20), to in (-20i64..20, -20i64..20)) {
        let lit = spots(Segment { from: (from.0.saturating_mul(16), from.1.saturating_mul(16)), to: (to.0.saturating_mul(16), to.1.saturating_mul(16)) }).unwrap();
        let (dx, dy) = (to.0.saturating_sub(from.0), to.1.saturating_sub(from.1));
        let wide = dx.saturating_abs() >= dy.saturating_abs();
        let (major, minor) = if wide { (dx, dy) } else { (dy, dx) };
        prop_assert_eq!(i64::try_from(lit.len()).unwrap(), major.saturating_abs());
        for (step, &(x, y)) in (0i64..).zip(&lit) {
            let (along, across) = if wide { (x.saturating_sub(from.0), y.saturating_sub(from.1)) } else { (y.saturating_sub(from.1), x.saturating_sub(from.0)) };
            prop_assert_eq!(along, step.saturating_mul(major.signum()));
            let off = across.saturating_mul(major).saturating_sub(along.saturating_mul(minor)).saturating_abs();
            prop_assert!(off.saturating_mul(2) <= major.saturating_abs());
        }
    }

    /// 端点を整数の画素だけ平行移動すると、灯る画素も同じだけ動く。
    #[test]
    fn translation_by_whole_pixels_moves_the_lit_pixels(line in segment(), by in (-1000i64..1000, -1000i64..1000)) {
        let moved = |(x, y): (i64, i64)| (x.saturating_add(by.0.saturating_mul(16)), y.saturating_add(by.1.saturating_mul(16)));
        let shifted = spots(Segment { from: moved(line.from), to: moved(line.to) }).unwrap();
        let expected: Vec<_> = spots(line).unwrap().into_iter().map(|(x, y)| (x.saturating_add(by.0), y.saturating_add(by.1))).collect();
        prop_assert_eq!(shifted, expected);
    }

    /// 線が菱形の内側を通る画素は、終点の菱形でなければ灯る。灯る画素の菱形 (境を含む) は線に触れる。重なりは無く、進む向きに並ぶ。
    #[test]
    fn lit_pixels_are_the_diamonds_the_line_passes(line in segment()) {
        let lit = spots(line).unwrap();
        let (to, from) = (line.to, line.from);
        let span = |a: i64, b: i64| a.min(b).div_euclid(16).saturating_sub(1)..=a.max(b).div_euclid(16).saturating_add(2);
        for y in span(from.1, to.1) {
            for x in span(from.0, to.0) {
                let holds_end = to.0.saturating_sub(x.saturating_mul(16)).saturating_abs().saturating_add(to.1.saturating_sub(y.saturating_mul(16)).saturating_abs()) <= 8;
                if from != to && sampled(line, (x, y), 8) && !holds_end {
                    prop_assert!(lit.contains(&(x, y)), "通る画素 {:?} が灯らない", (x, y));
                }
            }
        }
        for &at in &lit {
            prop_assert!(sampled(line, at, 9), "線に触れない画素 {:?}", at);
        }
        let along = |&(x, y): &(i64, i64)| x.saturating_mul(to.0.saturating_sub(from.0)).saturating_add(y.saturating_mul(to.1.saturating_sub(from.1)));
        prop_assert!(lit.windows(2).all(|pair| along(&pair[0]) <= along(&pair[1]) && pair[0] != pair[1]));
    }

    /// 整数の端点の線は、画素の中心を結ぶ 28.4 の線と同じ画素で、折れ線は線の並びをつないだもの。
    #[test]
    fn integer_lines_match_the_fixed_point_ones(from in (-20i64..20, -20i64..20), to in (-20i64..20, -20i64..20), next in (-20i64..20, -20i64..20)) {
        let at = |(x, y): (i64, i64)| (x.saturating_mul(16), y.saturating_mul(16));
        let drawn = cosmetic(Segment { from, to }).unwrap();
        let steps = from.0.abs_diff(to.0).max(from.1.abs_diff(to.1));
        prop_assert_eq!(u64::try_from(drawn.len()).unwrap(), steps);
        prop_assert_eq!(&drawn, &spots(Segment { from: at(from), to: at(to) }).unwrap());
        let joined = path(&[at(from), at(to), at(next)]).unwrap();
        let mut expected = drawn;
        expected.extend(cosmetic(Segment { from: to, to: next }).unwrap());
        prop_assert_eq!(joined, expected);
        prop_assert_eq!(path(&[at(from)]), Some(Vec::new()));
    }
}
