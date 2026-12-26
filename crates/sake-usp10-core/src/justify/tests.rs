//! 幅の割り振りの試験。

use proptest::prelude::*;

use super::{Weight, justified, weight_of};

/// どの組でも、二つ以上のグリフなら幅の変化は余さず分かれ、広げるときに最後のグリフは動かない。
#[test]
fn the_whole_change_is_spread() {
    for count in 2..7usize {
        for pattern in 0..1u32 << count {
            let weights: Vec<Weight> = (0..count).map(|at| match pattern >> at & 1 {
                0 => Weight::Character,
                _ if at % 3 == 1 => Weight::Hidden,
                _ => Weight::Blank,
            }).collect();
            let steps: Vec<i32> = (3..).step_by(4).take(count).collect();
            for extra in -90..200 {
                let wide = justified(&weights, &steps, extra);
                let change: i32 = wide.iter().zip(&steps).map(|(wide, step)| wide.strict_sub(*step)).sum();
                assert_eq!(change, extra);
                assert!(extra <= 0 || wide.last() == steps.last());
            }
        }
    }
    assert_eq!(justified(&[Weight::Blank], &[9], 40), [9]);
}

/// 扱いと進みの組。
fn glyph() -> impl Strategy<Value = (Weight, i32)> {
    (prop_oneof![Just(Weight::Character), Just(Weight::Blank), Just(Weight::Hidden)], prop_oneof![0i32..40, -5000i32..5000])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 幅の変化は余さず分かれ、広げるときは最後のグリフが動かず、縮めるときはどの二つの分も 1 より離れない。
    #[test]
    fn the_change_is_shared(glyphs in proptest::collection::vec(glyph(), 2..12), extra in prop_oneof![-200i32..400, -100_000i32..100_000]) {
        let weights: Vec<Weight> = glyphs.iter().map(|glyph| glyph.0).collect();
        let steps: Vec<i32> = glyphs.iter().map(|glyph| glyph.1).collect();
        let wide = justified(&weights, &steps, extra);
        let parts: Vec<i64> = wide.iter().zip(&steps).map(|(wide, step)| i64::from(*wide).strict_sub(i64::from(*step))).collect();
        prop_assert_eq!(parts.iter().sum::<i64>(), i64::from(extra));
        if extra > 0 {
            prop_assert_eq!(parts.last(), Some(&0));
        } else {
            let (least, most) = (parts.iter().min().copied().unwrap_or(0), parts.iter().max().copied().unwrap_or(0));
            prop_assert!(most.strict_sub(least) <= 1);
        }
    }

    /// 扱いは印の下の 4 ビットと幅の無い印だけで決まり、空白は幅が無ければ隠れ、文字は幅が無ければ扱えない。
    #[test]
    fn a_mark_is_weighed_by_five_bits(mark: u16, class in prop_oneof![Just(2u16), Just(4), 0u16..16]) {
        let mark = mark & !0xF | class;
        prop_assert_eq!(weight_of(mark), weight_of(mark & 0x4F));
        let expected = [(0x02, Weight::Character), (0x04, Weight::Blank), (0x44, Weight::Hidden)];
        prop_assert_eq!(weight_of(mark), expected.iter().find(|(bits, _)| *bits == mark & 0x4F).map(|(_, weight)| *weight));
    }
}
