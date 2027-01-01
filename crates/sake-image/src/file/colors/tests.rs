use proptest::prelude::*;

use super::*;
use crate::file::Extras;

/// ICC の区切りを持つ JPEG の始まり。
fn jpeg(parts: &[(u8, u8, Vec<u8>)]) -> Vec<u8> {
    let mut file = vec![0xff, 0xd8];
    for (number, count, profile) in parts {
        let length = u16::try_from(profile.len().saturating_add(16)).expect("短い区切り");
        file.extend([0xff, 0xe2]);
        file.extend(length.to_be_bytes());
        file.extend(b"ICC_PROFILE\0");
        file.extend([*number, *count]);
        file.extend(profile);
    }
    file
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 並べた色の数は、開いたときに数えた数。
    #[test]
    fn the_listed_colors_are_counted(parts in proptest::collection::vec((0_u8..4, 0_u8..4, proptest::collection::vec(any::<u8>(), 0..4)), 0..4)) {
        let file = jpeg(&parts);
        let listed = colors(Container::Jpeg, &file).len();
        prop_assert_eq!(Extras::of_jpeg(&file).0.profiles, Profiles::Listed(u32::try_from(listed).expect("少ない数")));
    }
}
