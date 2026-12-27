use super::*;
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_region_is_a_header_and_its_rects(count in prop_oneof![0..64u32, any::<u32>()]) {
        let rects = u64::from(count).saturating_mul(16);
        let whole = u32::try_from(rects.saturating_add(32)).ok();
        prop_assert_eq!(region(count), whole);
        prop_assert_eq!(region_header(count), u32::try_from(rects).ok().map(|rects| [32, 1, count, rects]));
    }

    #[test]
    fn a_light_is_one_of_two_sizes(size in prop_oneof![0..256u32, any::<u32>()], short in 1..32usize, long in 1..48usize) {
        let expected = [short, long].iter().any(|words| u64::try_from(*words).is_ok_and(|words| words.saturating_mul(4) == u64::from(size)));
        prop_assert_eq!(light_of(size, LightWords { first: short, second: long }), expected);
    }
}
