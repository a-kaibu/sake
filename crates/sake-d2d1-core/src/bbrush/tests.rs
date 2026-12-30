use proptest::prelude::*;
use sake_vector::brush::Look;
use sake_winapi::args::{ComObject, EnumNumber};

use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_vector::form::Format;
use sake_vector::image::{Area, Image};
use sake_vector::real::Real;
use sake_winapi::guest::{Guest, Va};

use crate::cases::D2d1Case;
use crate::tests::{put, words as read};
use super::{Scale, Sourced, get_source_rectangle, set_source_rectangle, windowed, BitmapBrush, BitmapBrushes, Modes, Sampling, State, get_extend_mode_x, get_extend_mode_y, get_interpolation_mode, get_interpolation_mode1, set_extend_mode_x, set_extend_mode_y, set_interpolation_mode, set_interpolation_mode1};

/// 番地 1 にだけブラシがある並び。
struct One(BitmapBrush);

impl BitmapBrushes for One {
    fn bitmap_brush_mut(&mut self, at: u32) -> Option<&mut BitmapBrush> {
        (at == 1).then_some(&mut self.0)
    }
}

fn one() -> One {
    One(BitmapBrush { look: Look::PLAIN, modes: Modes::PLAIN, bitmap: 0, source: None })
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

proptest! {
    #[test]
    fn windows_take_the_source_texels(left in -3i32..3, top in -3i32..3, wide in -2i32..5, tall in -2i32..5) {
        let mut image = Image::new([4, 4], Format { code: 87, alpha: 1 }).unwrap();
        for (x, y) in (Area { left: 0, top: 0, right: 4, bottom: 4 }).places() {
            image.paint(Point { x, y }, [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 7, 255]);
        }
        let rect = [left, top, left.wrapping_add(wide), top.wrapping_add(tall)].map(Real::from_int);
        let made = windowed(&image, Scale([Real::ONE; 2]), rect).unwrap();
        prop_assert_eq!(made.is_some(), wide > 0 && tall > 0);
        if let Some(made) = made {
            prop_assert_eq!(made.pixels(), [wide.cast_unsigned(), tall.cast_unsigned()]);
            for (x, y) in (Area { left: 0, top: 0, right: wide.cast_unsigned(), bottom: tall.cast_unsigned() }).places() {
                let held = [left.wrapping_add(x.cast_signed()), top.wrapping_add(y.cast_signed())];
                let expected = u32::try_from(held[0]).ok().zip(u32::try_from(held[1]).ok()).and_then(|(x, y)| image.color(Point { x, y }));
                prop_assert_eq!(made.color(Point { x, y }), Some(expected.unwrap_or([0; 4])));
            }
        }
        let parted = windowed(&image, Scale([Real::ONE; 2]), [Real::of(0.5), Real::ZERO, Real::from_int(2), Real::from_int(2)]);
        prop_assert_eq!(parted, Err(D2d1Case::UnmeasuredOptions));
    }

    #[test]
    fn the_source_is_read_back(words in any::<[u32; 4]>()) {
        let mut brushes = one();
        let mut memory = BTreeMap::new();
        memory.extend((0x100..0x210).map(|at| (at, 0)));
        put(&mut memory, 0x100, &words);
        let this = ComObject(1);
        let state = Sourced { brushes: &mut brushes, guest: Guest::sole(&mut memory) };
        prop_assert!(set_source_rectangle(state, (this, Va::new(0x100))).is_err());
        brushes.0.source = Some([Real::ZERO; 4]);
        set_source_rectangle(Sourced { brushes: &mut brushes, guest: Guest::sole(&mut memory) }, (this, Va::new(0x100))).unwrap();
        get_source_rectangle(Sourced { brushes: &mut brushes, guest: Guest::sole(&mut memory) }, (this, Va::new(0x200))).unwrap();
        prop_assert_eq!(read(&mut memory, 0x200, 4), words.to_vec());
    }
}

proptest! {
    #[test]
    fn parts_are_taken_without_mixing(sampling in 0u32..6, part in any::<bool>()) {
        let image = Image::new([4, 4], Format { code: 87, alpha: 1 }).unwrap();
        let size = if part { 2 } else { 4 };
        let source = Some([0, 0, size, size].map(Real::from_int));
        let brush = BitmapBrush { look: Look::PLAIN, modes: Modes { sampling, ..Modes::PLAIN }, bitmap: 1, source };
        let repeated = brush.repeated(&image, Scale([Real::ONE; 2]));
        prop_assert_eq!(repeated.is_ok(), !part || sampling == 0);
    }
}
