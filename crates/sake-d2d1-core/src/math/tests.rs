use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::tests::{put, words as stored};

fn memory() -> BTreeMap<u32, u8> {
    (0x100..0x140).map(|at| (at, 0)).collect()
}

#[test]
fn sine_and_cosine_are_written_in_order() {
    let mut memory = memory();
    let args = (Real::ZERO, Va::new(0x100), Va::new(0x100));
    assert_eq!(sin_cos(Guest::sole(&mut memory), args), Ok(VOID));
    assert_eq!(stored(&mut memory, 0x100, 1), [Real::ONE.bits()]);
    assert!(sin_cos(Guest::sole(&mut memory), (Real::ZERO, Va::new(0), Va::new(0x100))).is_err());
}

#[test]
fn unknown_spaces_give_black_without_reading() {
    let mut memory = memory();
    put(&mut memory, 0x100, &[7; 4]);
    let args = (Va::new(0x100), EnumNumber(9), EnumNumber(9), Va::new(0));
    assert_eq!(convert_color_space(Guest::sole(&mut memory), args), Ok(Answer::new(0x100)));
    assert_eq!(stored(&mut memory, 0x100, 4), [0; 4]);
}

proptest! {
    #[test]
    fn inverting_round_trips(scale in 1_u8..8, shift in any::<u8>()) {
        let mut memory = memory();
        let [scale, shift] = [scale, shift].map(|value| Real::from_int(i32::from(value)).bits());
        put(&mut memory, 0x100, &[scale, 0, 0, scale, shift, shift]);
        let at = (Va::new(0x100),);
        prop_assert_eq!(is_matrix_invertible(Guest::sole(&mut memory), at), Ok(Answer::new(1)));
        prop_assert_eq!(invert_matrix(Guest::sole(&mut memory), at), Ok(Answer::new(1)));
        prop_assert_eq!(is_matrix_invertible(Guest::sole(&mut memory), at), Ok(Answer::new(1)));
    }

    #[test]
    fn the_sine_of_a_zero_angle_needs_both_places(cosine in 0x120_u32..0x13C) {
        let mut memory = memory();
        let args = (Real::ZERO, Va::new(0x100), Va::new(cosine));
        prop_assert_eq!(sin_cos(Guest::sole(&mut memory), args), Ok(VOID));
        prop_assert_eq!(stored(&mut memory, cosine, 1), [Real::ONE.bits()]);
    }

    #[test]
    fn the_same_space_copies_the_color(color in any::<[u32; 4]>(), space in 1_u32..3) {
        let mut memory = memory();
        put(&mut memory, 0x100, &color);
        let args = (Va::new(0x120), EnumNumber(space), EnumNumber(space), Va::new(0x100));
        prop_assert_eq!(convert_color_space(Guest::sole(&mut memory), args), Ok(Answer::new(0x120)));
        prop_assert_eq!(stored(&mut memory, 0x120, 4), color.to_vec());
    }
}
