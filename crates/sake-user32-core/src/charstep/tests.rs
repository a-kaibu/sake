//! 文字の進み方と番地の性質の試験。

use proptest::prelude::*;

use super::{Cursor, Pair, is_lead, next_width};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 終わりの 0 では進まず、先頭のバイトと 0 でない次のバイトだけが 2。
    #[test]
    fn the_next_character_is_one_or_two_bytes(first in any::<u8>(), second in any::<u8>(), low in any::<u8>(), high in any::<u8>()) {
        let lead = is_lead(&[(low, high)], first);
        prop_assert_eq!(lead, low <= first && first <= high);
        let width = next_width(Pair { first, second }, lead);
        prop_assert_eq!(width, if first == 0 { 0 } else if lead && second != 0 { 2 } else { 1 });
    }

    /// 番地は回りながら、バイトか単位の分だけ動く。
    #[test]
    fn the_cursor_moves_by_bytes_and_units(at in any::<u32>(), count in any::<u32>()) {
        let cursor = Cursor(at);
        prop_assert_eq!(cursor.forward(count).since(cursor), count);
        prop_assert_eq!(cursor.since(cursor.back(count)), count);
        prop_assert_eq!(cursor.since(cursor.back_units(count)), count.wrapping_mul(2));
    }
}
