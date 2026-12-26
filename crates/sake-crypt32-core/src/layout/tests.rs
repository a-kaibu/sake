use super::{Layout, words};
use proptest::prelude::*;

proptest! {
    #[test]
    fn every_placed_value_is_found_at_its_address(base in any::<u32>(), header in 0_usize..40,
                                                  values in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..20), 0..6)) {
        let mut layout = Layout::new(base, header);
        let placed: Vec<[u32; 2]> = values.iter().map(|value| layout.blob(value).unwrap()).collect();
        let bytes = layout.finish(&vec![0xee; header]).unwrap();
        prop_assert_eq!(bytes.len().is_multiple_of(8) || values.iter().all(Vec::is_empty), true);
        for (value, [size, at]) in values.iter().zip(placed) {
            prop_assert_eq!(usize::try_from(size).unwrap(), value.len());
            if value.is_empty() {
                prop_assert_eq!(at, 0);
            } else {
                let start = usize::try_from(at.wrapping_sub(base)).unwrap();
                prop_assert_eq!(start % 8, 0);
                prop_assert_eq!(&bytes[start..][..value.len()], value.as_slice());
            }
        }
    }

    #[test]
    fn words_are_little_endian(values in proptest::collection::vec(any::<u32>(), 0..8)) {
        let bytes = words(values.iter());
        prop_assert_eq!(bytes.len(), values.len().saturating_mul(4));
        prop_assert!(bytes.as_chunks::<4>().0.iter().zip(&values).all(|(chunk, value)| *chunk == value.to_le_bytes()));
    }
}
