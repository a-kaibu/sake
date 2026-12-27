use proptest::prelude::*;
use sake_vector::brush::Look;
use sake_winapi::args::{ComObject, EnumNumber};

use super::{BitmapBrush, BitmapBrushes, Modes, Sampling, State, get_extend_mode_x, get_extend_mode_y, get_interpolation_mode, get_interpolation_mode1, set_extend_mode_x, set_extend_mode_y, set_interpolation_mode, set_interpolation_mode1};

/// 番地 1 にだけブラシがある並び。
struct One(BitmapBrush);

impl BitmapBrushes for One {
    fn bitmap_brush_mut(&mut self, at: u32) -> Option<&mut BitmapBrush> {
        (at == 1).then_some(&mut self.0)
    }
}

fn one() -> One {
    One(BitmapBrush { look: Look::PLAIN, modes: Modes::PLAIN, bitmap: 0 })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn only_known_numbers_are_kept(first in 0u32..3, second in 0u32..6, other in any::<u32>()) {
        let mut brushes = one();
        let this = ComObject(1);
        for (across, down, sampling) in [(first, first, second), (other, other, other)] {
            set_extend_mode_x(State { brushes: &mut brushes }, (this, EnumNumber(across))).unwrap();
            set_extend_mode_y(State { brushes: &mut brushes }, (this, EnumNumber(down))).unwrap();
            set_interpolation_mode1(State { brushes: &mut brushes }, (this, EnumNumber(sampling))).unwrap();
        }
        let extend = if other < 3 { other } else { first };
        let sampling = if other < 6 { other } else { second };
        prop_assert_eq!(get_extend_mode_x(State { brushes: &mut brushes }, (this,)).unwrap().value, extend);
        prop_assert_eq!(get_extend_mode_y(State { brushes: &mut brushes }, (this,)).unwrap().value, extend);
        prop_assert_eq!(get_interpolation_mode1(State { brushes: &mut brushes }, (this,)).unwrap().value, sampling);
        prop_assert_eq!(get_interpolation_mode(State { brushes: &mut brushes }, (this,)).unwrap().value, sampling.min(1));
        set_interpolation_mode(State { brushes: &mut brushes }, (this, EnumNumber(other))).unwrap();
        let legacy = if other < 2 { other } else { sampling };
        prop_assert_eq!(get_interpolation_mode1(State { brushes: &mut brushes }, (this,)).unwrap().value, legacy);
    }

    #[test]
    fn only_known_numbers_make_a_brush(across in 0u32..6, down in 0u32..6, sampling in 0u32..8) {
        let extends = [0, 1, 2].contains(&across) && [0, 1, 2].contains(&down);
        let modes = Modes { across, down, sampling };
        prop_assert_eq!(modes.acceptable(Sampling::Bitmap), extends && sampling < 2);
        prop_assert_eq!(modes.acceptable(Sampling::Interpolation), extends && sampling < 6);
    }

    #[test]
    fn other_objects_stop(at in 2u32..) {
        let mut brushes = one();
        let refused = get_extend_mode_x(State { brushes: &mut brushes }, (ComObject(at),)).is_err();
        prop_assert!(refused);
    }
}
