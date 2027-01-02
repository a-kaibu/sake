use proptest::prelude::*;

use super::{Converted, ascii};

proptest! {
    #[test]
    fn ascii_moves_as_far_as_the_room(input in proptest::collection::vec(any::<u8>(), 0..40), room in 0_u64..50) {
        // 一バイトずつ移すモデル
        let mut moved = 0;
        while moved < input.len() && u64::try_from(moved).unwrap() < room {
            moved = moved.saturating_add(1);
        }
        let expected = input.iter().all(|byte| *byte < 0x80).then_some(Converted { moved, whole: moved == input.len() });
        prop_assert_eq!(ascii(&input, room), expected);
    }
}
