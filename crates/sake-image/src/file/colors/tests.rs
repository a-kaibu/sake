use proptest::prelude::*;

use super::*;
use crate::file::Extras;
use crate::file::jpeg::page_colors;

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
        let listed = colors(Container::Jpeg, &file, 0).len();
        prop_assert_eq!(Extras::of_jpeg(&file).0.profiles(0), Profiles::Listed(u32::try_from(listed).expect("少ない数")));
    }

    /// ICC の札が UNDEFINED のページはその中身を、ほかの型なら何も持たない。
    #[test]
    fn a_page_lists_its_profile_by_kind(kind in 1_u16..8, held in proptest::collection::vec(any::<u8>(), 5..20)) {
        let mut data = b"II*\0".to_vec();
        data.extend(8_u32.to_le_bytes());
        data.extend(1_u16.to_le_bytes());
        data.extend(34675_u16.to_le_bytes());
        data.extend(kind.to_le_bytes());
        data.extend(u32::try_from(held.len()).expect("短い").to_le_bytes());
        data.extend(26_u32.to_le_bytes());
        data.extend(0_u32.to_le_bytes());
        data.extend(&held);
        let expected = if kind == 7 { vec![Color::Profile(held)] } else { Vec::new() };
        prop_assert_eq!(page_colors(&data, 8), expected);
    }
}
