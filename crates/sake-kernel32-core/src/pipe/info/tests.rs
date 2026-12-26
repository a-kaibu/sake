//! パイプへの問い合わせに返す数の試験。

use super::{Made, kind, message_left, mode_of, room, way};
use crate::pipe::link::{Mode, Side};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn kind_bits_name_the_three_properties(server: bool, message: bool, local: bool) {
        let expected: u32 = [(1, server), (4, message), (8, local)].into_iter().filter(|(_, held)| *held).map(|(bit, _)| bit).sum();
        prop_assert_eq!(kind(if server { Side::Server } else { Side::Client }, Made { message, local }), expected);
    }

    #[test]
    fn mode_bits_come_back(message: bool, nowait: bool, value in prop_oneof![0u32..8, any::<u32>()]) {
        let mode = Mode { message, nowait };
        prop_assert_eq!(way(mode), u32::from(nowait) | u32::from(message) << 1);
        prop_assert_eq!(mode_of(way(mode)), Some(mode));
        prop_assert_eq!(mode_of(value).map(way), (value < 4).then_some(value));
    }

    #[test]
    fn sizes_match_wide_arithmetic(value in prop_oneof![0u32..3, any::<u32>(), u32::MAX - 2..=u32::MAX]) {
        prop_assert_eq!(u64::from(message_left(value)), (1u64 << 32).saturating_sub(u64::from(value)).rem_euclid(1 << 32));
        prop_assert_eq!(room(value), [value, 4096][usize::from(value == 0)]);
    }
}
