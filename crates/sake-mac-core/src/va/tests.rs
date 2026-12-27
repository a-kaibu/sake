use proptest::prelude::*;

use super::VaList;

proptest! {
    /// 整数は 8、小数は 16 ずつ退避の場所を進み、尽きた後はどちらもスタックを 8 ずつ進む。
    #[test]
    fn arguments_follow_one_another(kinds in prop::collection::vec(any::<bool>(), 0..24)) {
        let start = [&0_u32.to_le_bytes()[..], &48_u32.to_le_bytes(), &0x9000_u64.to_le_bytes(), &0x1000_u64.to_le_bytes()].concat();
        let mut list = VaList::read(start.clone().try_into().unwrap());
        prop_assert_eq!(list.bytes(), start);
        let (mut integers, mut doubles, mut stacked) = (0_u64, 0_u64, 0_u64);
        for double in kinds {
            let (at, expected) = if double {
                let expected = if doubles < 8 {
                    doubles = doubles.saturating_add(1);
                    0x1030_u64.saturating_add(doubles.saturating_sub(1).saturating_mul(16))
                } else {
                    stacked = stacked.saturating_add(1);
                    0x9000_u64.saturating_add(stacked.saturating_sub(1).saturating_mul(8))
                };
                (list.double(), expected)
            } else {
                let expected = if integers < 6 {
                    integers = integers.saturating_add(1);
                    0x1000_u64.saturating_add(integers.saturating_sub(1).saturating_mul(8))
                } else {
                    stacked = stacked.saturating_add(1);
                    0x9000_u64.saturating_add(stacked.saturating_sub(1).saturating_mul(8))
                };
                (list.integer(), expected)
            };
            prop_assert_eq!(at, expected);
        }
    }
}
