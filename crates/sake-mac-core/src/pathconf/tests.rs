use proptest::prelude::*;

use super::{Volume, value};

proptest! {
    /// 項目は 1 から 27 の中だけにある。
    #[test]
    fn known_names_have_one_value(name in any::<i32>()) {
        for volume in [Volume::Disk, Volume::Null] {
            if value(volume, name).is_some() {
                prop_assert!((1..=27).contains(&name));
            }
        }
    }
}
