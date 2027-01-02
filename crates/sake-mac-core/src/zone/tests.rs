use proptest::prelude::*;

use super::{NAME, Part, copied};

proptest! {
    /// 一文字ずつ数える素朴な取り出しと比べる。
    #[test]
    fn the_bytes_are_the_part_that_fits(location in 0_u64..5, length in 0_u64..5, capacity in prop::option::of(0_u64..5)) {
        let expected = (location.saturating_add(length) <= 3).then(|| {
            let limit = match capacity {
                Some(capacity) => capacity.min(length),
                None => length,
            };
            let mut bytes = Vec::new();
            for (at, byte) in (0_u64..).zip(NAME) {
                if at >= location && at < location.saturating_add(limit) {
                    bytes.push(*byte);
                }
            }
            bytes
        });
        prop_assert_eq!(copied(Part { location, length }, capacity).map(<[u8]>::to_vec), expected);
    }
}
