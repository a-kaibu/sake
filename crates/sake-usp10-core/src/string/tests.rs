//! 文字列の切り詰めと対応の試験。

use proptest::prelude::*;

use super::{Fit, Span, char_at, fitted, place};
use crate::position::Stops;

/// 部分の文字の数と、文字ごとの幅から、部分の並びを組む。
fn built(parts: &[Vec<i32>]) -> (Vec<Span>, Vec<i32>) {
    let mut spans = Vec::new();
    let mut widths = Vec::new();
    for part in parts {
        spans.push(Span { at: widths.len(), len: part.len(), stops: Stops::Every });
        widths.extend(part);
    }
    (spans, widths)
}

fn parts() -> impl Strategy<Value = Vec<Vec<i32>>> {
    proptest::collection::vec(proptest::collection::vec(0i32..40, 1..5), 1..5)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 収まる文字は、和が幅を越えない先頭の並びで、幅を使い切った後の部分の始めは越えない。
    #[test]
    fn the_fit_is_the_longest_prefix(parts in parts(), limit in 0i32..300) {
        let (spans, widths) = built(&parts);
        let starts: Vec<usize> = spans.iter().map(|span| span.at).collect();
        let Fit { chars, inside, size } = fitted(&widths, &starts, limit).expect("小さい幅");
        prop_assert_eq!(size, widths.iter().sum::<i32>());
        prop_assert_eq!(inside, widths.iter().take(chars).sum::<i32>());
        prop_assert!(inside <= limit || chars == 0);
        if let Some(next) = widths.get(chars) {
            let after = inside.strict_add(*next);
            prop_assert!(after > limit || inside == limit && starts.contains(&chars));
        }
    }

    /// 文字の前の境目は、前の文字の幅の和で、後ろの境目はその文字の幅を足した値。文字の前の半分の位置の文字はその文字。
    #[test]
    fn places_go_through_the_parts(parts in parts()) {
        let (spans, widths) = built(&parts);
        let mut start = 0i32;
        for (at, &width) in widths.iter().enumerate() {
            prop_assert_eq!(place(&spans, &widths, at, false), Some(start));
            prop_assert_eq!(place(&spans, &widths, at, true), Some(start.strict_add(width)));
            if width >= 3 {
                let found = char_at(&spans, &widths, start.strict_add(1));
                prop_assert_eq!(found, Some((i32::try_from(at).expect("少ない文字"), 0)));
            }
            start = start.strict_add(width);
        }
        prop_assert_eq!(place(&spans, &widths, widths.len(), false), None);
        prop_assert_eq!(char_at(&spans, &widths, -1), Some((-1, 1)));
    }
}
