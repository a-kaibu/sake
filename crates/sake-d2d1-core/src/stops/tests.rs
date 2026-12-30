use proptest::prelude::*;
use sake_vector::color::Route;
use sake_vector::ramp::Mix;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Asked, Described, Listed, Made, Rejected, State, StopCollections, described, get_buffer_precision, get_extend_mode, get_gradient_stop_count, get_gradient_stops, get_gradient_stops1};
use crate::tests::{process, words};

/// 番地 1 にだけ並びがある。
struct One;

impl StopCollections for One {
    fn made(&self, at: u32) -> Option<Made> {
        (at == 1).then_some(Made::Legacy { linear: false })
    }

    fn listed(&self, at: u32) -> Option<(&[[u32; 5]], u32)> {
        (at == 1).then_some((&[[1, 2, 3, 4, 5], [6, 7, 8, 9, 10]], 2))
    }
}

proptest! {
    #[test]
    fn colors_are_listed(count in 0u32..4) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x180).map(|at| (at, 0)).collect();
        let listed = |memory: &mut BTreeMap<u32, u8>, call: fn(Listed<'_>, (ComObject, Va, DataLength)) -> _| call(Listed { collections: &One, guest: Guest::new(memory, process()) }, (ComObject(1), Va::new(0x100), DataLength(count)));
        let held = count.min(2).wrapping_mul(5);
        for call in [get_gradient_stops, get_gradient_stops1] {
            prop_assert_eq!(listed(&mut memory, call), Ok(Answer::new(0)));
            prop_assert_eq!(words(&mut memory, 0x100, held), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].into_iter().zip(0..held).map(|(word, _)| word).collect::<Vec<u32>>());
        }
        let mut values = |this| get_gradient_stop_count(Listed { collections: &One, guest: Guest::new(&mut memory, process()) }, (ComObject(this),));
        prop_assert_eq!(values(1), Ok(Answer::new(2)));
        prop_assert!(values(2).is_err());
        prop_assert_eq!(get_extend_mode(Listed { collections: &One, guest: Guest::new(&mut memory, process()) }, (ComObject(1),)), Ok(Answer::new(2)));
    }

    #[test]
    fn only_known_numbers_describe_a_collection(count in 0u32..3, pre in 0u32..4, post in 0u32..4, precision in 0u32..8, extend in 0u32..4, mode in 0u32..3) {
        let answer = described(Asked { count, pre, post, precision, extend, mode });
        let known = count > 0 && [1, 2].contains(&pre) && [1, 2].contains(&post) && precision < 6 && extend < 3 && mode < 2;
        match answer {
            Ok(held) => {
                prop_assert!(known && precision > 0);
                prop_assert_eq!(held, Described { pre, post, precision, premultiplied: mode == 1 });
            }
            Err(Rejected::Precision) => prop_assert!(known && precision == 0),
            Err(Rejected::Argument) => prop_assert!(!known),
        }
    }

    #[test]
    fn legacy_collections_read_as_described(linear in any::<bool>()) {
        let made = Made::Legacy { linear };
        prop_assert_eq!(made.gamma(), u32::from(linear));
        prop_assert_eq!(made.description(), Described { pre: if linear { 2 } else { 1 }, post: 1, precision: 1, premultiplied: false });
        prop_assert_eq!(Made::Context(made.description()).gamma(), u32::from(linear));
    }

    #[test]
    fn only_byte_tables_are_drawn(pre in 1u32..3, post in 1u32..3, precision in 1u32..6, premultiplied in any::<bool>()) {
        let drawing = Made::Context(Described { pre, post, precision, premultiplied }).drawing();
        prop_assert_eq!(drawing.is_some(), precision == 1);
        let route = if pre == post { Route::Same } else if pre == 1 { Route::Decode } else { Route::Encode };
        let mix = if premultiplied { Mix::Premultiplied(route) } else { Mix::Encoded(route) };
        prop_assert!(drawing.is_none_or(|drawing| drawing == mix));
    }

    #[test]
    fn other_objects_stop(at in 2u32..) {
        let refused = get_buffer_precision(State { collections: &One }, (ComObject(at),)).is_err();
        prop_assert!(refused);
    }
}
