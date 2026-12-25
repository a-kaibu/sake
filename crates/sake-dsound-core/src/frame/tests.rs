//! フレームの境の性質。広い整数で数えたものと比べる。

use proptest::prelude::*;

use super::{FrameLen, start};

fn block() -> impl Strategy<Value = u16> {
    prop_oneof![Just(0u16), Just(1), Just(2), Just(4), any::<u16>()]
}

fn length() -> impl Strategy<Value = u32> {
    prop_oneof![0..10_000u32, (u32::MAX - 100_000)..=u32::MAX, any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn covering_is_the_next_whole_frame(bytes in length(), block in block()) {
        let step = u64::from(block.max(1));
        let expected = u64::from(bytes).div_ceil(step).saturating_mul(step);
        prop_assert_eq!(FrameLen::covering(bytes, block).map(|len| u64::from(len.get())), Some(expected).filter(|&len| u32::try_from(len).is_ok()));
    }

    #[test]
    fn start_is_the_frame_head_at_or_before(position in length(), block in block()) {
        let step = u64::from(block.max(1));
        let expected = u64::from(position).checked_div(step).unwrap_or(0).saturating_mul(step);
        prop_assert_eq!(u64::from(start(position, block)), expected);
    }
}
