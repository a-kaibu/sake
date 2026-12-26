use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn operations_follow_the_table(command in 0..20_u32, private: bool, realtime: bool, bitset in prop_oneof![Just(0), any::<u32>()]) {
        let op = command | if private { 128 } else { 0 } | if realtime { 256 } else { 0 };
        let wake = Ok(Operation::Wake { private });
        let wanted = match command {
            _ if realtime && ![0, 9, 11, 13].contains(&command) => Err(Errno::NoCall),
            9 | 10 if bitset == 0 => Err(Errno::Invalid),
            1 | 10 => wake,
            0 | 9 => Ok(Operation::Wait),
            2..=8 | 11..=13 => Ok(Operation::Other),
            _ => Err(Errno::NoCall),
        };
        prop_assert_eq!(operation(op, bitset), wanted);
    }
}
