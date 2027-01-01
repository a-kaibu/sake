use proptest::prelude::*;

use super::{length, widened};

proptest! {
    /// 正の数はその 2 倍のバイト数で、0 と負の数は無い。
    #[test]
    fn a_position_takes_two_bytes(number in any::<i32>()) {
        let expected = usize::try_from(number).ok().filter(|number| *number != 0).map(|number| number.saturating_mul(2));
        prop_assert_eq!(length(number.cast_unsigned()), expected);
    }

    /// 広げた並びは、元の符号つきの値と同じ。
    #[test]
    fn the_positions_keep_their_signs(positions in proptest::collection::vec(any::<i16>(), 0..8)) {
        let narrow: Vec<u8> = positions.iter().flat_map(|value| value.to_le_bytes()).collect();
        let wide: Vec<u8> = positions.iter().flat_map(|value| i32::from(*value).to_le_bytes()).collect();
        prop_assert_eq!(widened(&narrow), wide);
    }
}
