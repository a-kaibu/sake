use proptest::prelude::*;

use super::{Factory, drawable, known_factory, known_fill, succeeds_quietly};

/// 端の値が出やすい番号。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0..6_u32, any::<u32>()]
}

/// 半径の語と、その数が負か。
fn radius() -> impl Strategy<Value = (u32, bool)> {
    prop_oneof![
        any::<f32>().prop_map(|value| (value.to_bits(), value < 0.0)),
        Just((0x8000_0000, false)),
        Just((0xFFC0_0000, false)),
        Just((0xFF80_0000, true)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_the_listed_numbers_are_known(kind in number(), level in number()) {
        prop_assert_eq!(known_fill(kind), [0, 1].contains(&kind));
        prop_assert_eq!(known_factory(Factory { kind, level }), [0, 1].contains(&kind) && [0, 1, 2, 3].contains(&level));
    }

    #[test]
    fn a_failing_creation_leaves_an_error_only_after_the_first(kind in number(), level in number()) {
        let asked = Factory { kind, level };
        prop_assert!(succeeds_quietly(asked, true));
        prop_assert_eq!(succeeds_quietly(asked, false), kind == 1 || (kind == 0 && level != 0));
    }

    #[test]
    fn an_arc_is_judged_by_its_radii_and_two_choices(
        width in radius(),
        height in radius(),
        sweep in number(),
        size in number(),
        rest in any::<[u32; 3]>(),
    ) {
        let [x, y, tilt] = rest;
        let expected = !width.1 && !height.1 && sweep < 2 && size < 2;
        prop_assert_eq!(drawable([x, y, width.0, height.0, tilt, sweep, size]), expected);
    }
}
