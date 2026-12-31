//! 指定の選び方と色の変え方の性質。

use proptest::prelude::*;

use sake_vector::real::Real;

use super::*;

/// 対角が `scale`、他が 0 の行列。
fn diagonal(scale: Real) -> Matrix5 {
    let mut matrix = [Real::ZERO; 25];
    for at in [0, 6, 12, 18, 24] {
        if let Some(value) = matrix.get_mut(at) {
            *value = scale;
        }
    }
    matrix
}

fn matrixed() -> impl Strategy<Value = Matrixed> {
    (0_i32..2, 0_i32..2, 0_u32..3).prop_map(|(one, other, flags)| Matrixed { matrix: diagonal(Real::from_int(one)), gray: diagonal(Real::from_int(other)), flags })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_key_comes_before_the_matrix(pixel: u32, low: u32, high: u32, held in matrixed()) {
        let key = ColorKey { low, high };
        let both = Adjust { matrix: Some(held), key: Some(key), wrap: None };
        let grays = match held.flags {
            1 => Grays::Kept,
            ALT_GRAY => Grays::Other(&held.gray),
            _ => Grays::Matrix,
        };
        prop_assert_eq!(both.apply(pixel), Recolor { matrix: &held.matrix, grays }.apply(key.keyed(pixel)));
        prop_assert_eq!(Adjust { matrix: None, ..both }.apply(pixel), key.keyed(pixel));
        prop_assert_eq!(Adjust::default().apply(pixel), pixel);
        prop_assert!(!both.only_wraps() && Adjust::default().only_wraps());
    }

    #[test]
    fn the_bitmap_setting_hides_the_default(held in matrixed(), color: u32, kind in 2_u32..=LAST_TYPE, mode in 0_u32..6) {
        let mut attributes = Attributes::default();
        prop_assert_eq!(attributes.for_bitmap(), None);
        attributes.set(kind, Change::Matrix(Some(held)));
        prop_assert_eq!(attributes.for_bitmap(), None);
        attributes.set(0, Change::Matrix(Some(held)));
        prop_assert_eq!(attributes.for_bitmap().map(|found| found.only_wraps()), Some(false));
        attributes.set(1, Change::Key(None));
        prop_assert!(attributes.for_bitmap().is_some());
        attributes.set(1, Change::Key(Some(ColorKey { low: color, high: color })));
        attributes.set(1, Change::Key(None));
        prop_assert_eq!(attributes.for_bitmap(), None);
        let wrap = Wrap { mode, color };
        attributes.wrap = Some(wrap);
        prop_assert_eq!(attributes.for_bitmap().and_then(|found| found.wrap()), Some(wrap));
    }
}

proptest! {
    #[test]
    fn a_texture_follows_every_type_but_paints_like_a_bitmap(kind in 0_u32..6, keyed: bool, mode in proptest::option::of(0_u32..7)) {
        let mut attributes = Attributes { wrap: mode.map(|mode| Wrap { mode, color: 0 }), ..Attributes::default() };
        if keyed {
            attributes.set(kind, Change::Key(Some(ColorKey { low: 0, high: 0xff })));
        }
        let wrap = mode.unwrap_or(4);
        let made = attributes.textured();
        prop_assert_eq!(made.map(|made| (made.wrap, made.converted)), (wrap <= 4).then_some((wrap, keyed && kind < 5)));
        prop_assert_eq!(made.map(|made| made.adjust), (wrap <= 4).then_some(attributes.for_bitmap()));
    }
}
