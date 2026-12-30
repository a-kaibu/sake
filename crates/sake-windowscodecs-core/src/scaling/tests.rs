use std::rc::Rc;

use proptest::prelude::*;
use sake_image::{Depth, Format, Held, Interpolation, Scaler, Shrink, Size};

use super::*;
use crate::testing::kinds;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 初期化した大きさの変換だけが計算を持ち、参照は源を指す。断った後は形式だけを答える。
    #[test]
    fn only_a_ready_scaler_scales(source in 1_u32.., kind in kinds(), converts in any::<bool>(), side in 1_u32..8) {
        let size = Size { width: side, height: side };
        let scaler = Scaler::new(Interpolation::Nearest, Format::Bgra32, None, size, size).unwrap();
        let scaling = Scaling { source, kind, converts, shrink: Shrink::Whole, scaler: Rc::new(scaler), direct: false, held: Held::default() };
        let held = match (kind, converts) {
            (Kind::Bitmap | Kind::Clipper, false) => 2,
            (Kind::Clipper, true) | (Kind::Filter, false) => 3,
            (Kind::Bitmap | Kind::Filter, true) => 4,
        };
        prop_assert_eq!(scaling.holds(), vec![source; held]);
        let ready = State::Ready(scaling);
        prop_assert!(ready.ready().is_ok());
        prop_assert_eq!(ready.format(), Some(Format::Bgra32));
        let refused = State::Refused(Format::Gray8);
        prop_assert_eq!(refused.ready().err(), Some(Refusal::NotInitialized));
        prop_assert_eq!(refused.format(), Some(Format::Gray8));
        let new = State::New;
        prop_assert_eq!(new.ready().err(), Some(Refusal::NotInitialized));
        prop_assert_eq!(new.format(), None);
    }
}

proptest! {
    #[test]
    fn whole_lines_are_asked_only_for_eight_bit_colors_and_grays(depth in prop_oneof![Just(Depth::One), Just(Depth::Two), Just(Depth::Four), Just(Depth::Eight)]) {
        let indexed = !native(Format::Index(depth));
        prop_assert!(indexed);
        let wide = !native(Format::Rgba64) && !native(Format::Cmyk32) && !native(Format::Alpha8);
        prop_assert!(wide);
        let plain = native(Format::Bgr24) && native(Format::Gray8) && native(Format::Pbgra32);
        prop_assert!(plain);
    }
}
