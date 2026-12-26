//! ExtCreatePen の引数の性質。

use super::{Asked, PS_GEOMETRIC, PS_NULL, PS_USERSTYLE, Request, Shape, Styles, runs, shape, styles};
use proptest::prelude::*;

fn style() -> impl Strategy<Value = u32> {
    (0u32..16, any::<bool>()).prop_map(|(kind, geometric)| if geometric { kind | PS_GEOMETRIC } else { kind })
}

fn words(lengths: &[u32]) -> Vec<u8> {
    lengths.iter().flat_map(|length| length.to_le_bytes()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// PS_USERSTYLE の他の種類は、模様の引数が無いときだけ受ける。
    #[test]
    fn only_the_user_style_takes_runs(style in style(), count in prop_oneof![0u32..20, any::<u32>()], given in any::<bool>()) {
        prop_assume!(style & 0xF != PS_USERSTYLE);
        let expected = if count == 0 && !given { Styles::Unused } else { Styles::Invalid };
        prop_assert_eq!(styles(Request { style, count, given }), expected);
    }

    /// PS_USERSTYLE は 1 個から 16 個を読み、個数 0 で並びがあれば黙って断る。
    #[test]
    fn the_user_style_reads_one_word_for_each_run(count in prop_oneof![0u32..20, any::<u32>()], given in any::<bool>()) {
        let expected = match (count, given) {
            (0, true) => Styles::Silent,
            (1..=16, true) => Styles::Read { bytes: usize::try_from(count).unwrap().checked_mul(4).unwrap() },
            _ => Styles::Invalid,
        };
        prop_assert_eq!(styles(Request { style: PS_USERSTYLE, count, given }), expected);
    }

    /// 化粧のペンは 0 の長さを置けない。幾何のペンは、全部が 0 でなければ置ける。
    #[test]
    fn a_cosmetic_pen_takes_no_empty_run(lengths in proptest::collection::vec(0u32..5, 1..=16)) {
        let given = words(&lengths);
        let cosmetic = runs(PS_USERSTYLE, &given);
        prop_assert_eq!(cosmetic.is_some(), !lengths.contains(&0));
        let geometric = runs(PS_USERSTYLE | PS_GEOMETRIC, &given);
        prop_assert_eq!(geometric.is_some(), lengths.iter().any(|&length| length != 0));
        if let Some(runs) = geometric {
            prop_assert_eq!(runs.given(), lengths.as_slice());
        }
    }

    /// PS_NULL の化粧のペンは、太さによらず太さ 1 になる。
    #[test]
    fn a_null_pen_keeps_neither_marks_nor_width(width in any::<i32>()) {
        prop_assert_eq!(shape(Asked { style: PS_NULL, width }), Some(Shape { style: PS_NULL, width: 1, drawn: false }));
    }

    /// 化粧のペンの太さは 1 だけ。幾何のペンの破線は太さ 0 で作れず、8 と 9 は無い。
    #[test]
    fn refused_shapes_are_the_measured_ones(kind in 0u32..16, width in prop_oneof![0i32..4, any::<i32>()], geometric in any::<bool>()) {
        let style = if geometric { kind | PS_GEOMETRIC } else { kind };
        let made = shape(Asked { style, width }).is_some();
        let expected = if geometric {
            !(kind == 8 || kind == 9 || (1..=4).contains(&kind) && width == 0)
        } else {
            kind == PS_NULL || [0, 1, 2, 3, 4, 7, 8].contains(&kind) && width == 1
        };
        prop_assert_eq!(made, expected);
    }
}
