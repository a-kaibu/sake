//! 小さい入れ物へ書くものの性質。

use proptest::prelude::*;

use super::{Shrunk, shrink};
use crate::answers::full_size;
use crate::tree::node_len;
use crate::tree::tests::measured_tree;

proptest! {
    #[test]
    fn prop_the_written_part_fits_the_room(asked in 0_u32..2000) {
        let resource = measured_tree();
        let full = full_size(u32::try_from(resource.len()).expect("小さい"));
        let size = asked.checked_rem(full).expect("0 でない");
        match shrink(&resource, size).expect("固定情報がある") {
            Shrunk::Short => prop_assert!(size < 92),
            Shrunk::Cut(bytes) => {
                prop_assert!((92..96).contains(&size));
                prop_assert!(bytes.len() <= usize::try_from(size).expect("小さい"));
            }
            Shrunk::Fitted(bytes) => {
                prop_assert!(size >= 96);
                prop_assert!(bytes.len() <= usize::try_from(size).expect("小さい"));
                prop_assert!(node_len(&bytes).expect("根がある") <= resource.len());
                prop_assert_eq!(&bytes[2..40], &resource[2..40]);
            }
        }
    }
}
