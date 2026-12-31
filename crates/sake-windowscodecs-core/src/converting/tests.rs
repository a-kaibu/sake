use std::rc::Rc;

use proptest::prelude::*;
use sake_image::{Converting, Dither, Errors, Format, Order, Size};

use super::*;
use crate::testing::kinds;

fn ready(source: u32, kind: Kind, converts: bool, outside: bool, palette: Shown) -> Ready {
    let to = if converts { Format::Gray8 } else { Format::Bgra32 };
    let order = Order { from: Format::Bgra32, source: None, to, target: None, dither: Dither::of(0).unwrap(), clear: 0 };
    let outside = outside.then_some(Size { width: 1, height: 1 });
    Ready { source, kind, conversion: Rc::new(Converting::new(order).unwrap()), errors: Errors::default(), palette, outside }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 状態ごとの参照。ゲストの作った源の参照は持つ参照に数えず、Release が返す。
    #[test]
    fn the_holds_follow_the_state(source in 1_u32.., palette in 1_u32.., kind in kinds(), converts in any::<bool>(), outside in any::<bool>(), given in any::<bool>()) {
        let shown = if given { Shown::Given(palette) } else { Shown::None };
        let state = Converter::Ready(ready(source, kind, converts, outside, shown));
        let held = if converts && kind == Kind::Bitmap { 4 } else { 3 };
        let mut expected = if outside { Vec::new() } else { vec![source; held] };
        if given {
            expected.push(palette);
        }
        prop_assert_eq!(state.holds(), expected);
        prop_assert_eq!(state.outside(), outside.then_some((source, OUTSIDE_HOLDS)));
        prop_assert!(state.ready().is_ok());
        prop_assert_eq!(state.open(), Err(Refusal::WrongState));
        let refused = [
            (Converter::New, Vec::new(), None, true),
            (Converter::Refused(source), vec![source], None, true),
            (Converter::Broken(source), vec![source, source], None, false),
            (Converter::RefusedOutside(source), Vec::new(), Some((source, 1)), true),
            (Converter::BrokenOutside(source), Vec::new(), Some((source, 2)), false),
            (Converter::BrokenInked(source), Vec::new(), Some((source, 3)), false),
        ];
        for (state, holds, outer, open) in refused {
            prop_assert_eq!(state.holds(), holds);
            prop_assert_eq!(state.outside(), outer);
            prop_assert_eq!(state.open().is_ok(), open);
            prop_assert_eq!(state.ready().err(), Some(Refusal::WrongState));
        }
    }
}

proptest! {
    #[test]
    fn an_inked_source_ignores_the_dither(dither in any::<u32>(), kind in 13_u32..) {
        let asked = initializing::Asked { dither, palette: 0, threshold: 0.0, kind };
        prop_assert_eq!(chosen_dither(Format::Cmyk32, Format::Bgra32, asked), Ok(Dither::None));
        prop_assert_eq!(chosen_dither(Format::Bgr32, Format::Bgra32, asked), Err(Refusal::InvalidArgument));
        prop_assert!(clears(Format::Cmyk32));
        prop_assert!(!clears(Format::Bgr32));
    }

    #[test]
    fn a_given_palette_is_cut_to_the_format(colors in prop::collection::vec(any::<u32>(), 0..32), most in 1_usize..32) {
        let given = sake_image::Palette::custom(colors.clone()).unwrap();
        let asked = initializing::Asked { dither: 0, palette: 7, threshold: 0.0, kind: 0 };
        let (palette, shown) = target_colors(asked, most, Some(&given), None).unwrap().unwrap();
        prop_assert_eq!(palette.colors(), &colors[..colors.len().min(most)]);
        prop_assert_eq!(matches!(shown, Shown::Own(_)), colors.len() > most);
    }
}
