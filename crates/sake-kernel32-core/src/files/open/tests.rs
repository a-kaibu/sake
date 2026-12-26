use proptest::prelude::*;

use super::{Asked, CREATE_ALWAYS, CREATE_NEW, GENERIC_ALL, GENERIC_READ, GENERIC_WRITE, OPEN_EXISTING, TRUNCATE_EXISTING, marks_after, plain_attributes, refused, rights, undeletable};
use crate::files::attributes::{Attributes, Marks, READONLY};

/// どの権利の組も出るように、立つ所を少ない組から選ぶ。
fn mask() -> impl Strategy<Value = u32> {
    prop::collection::vec(prop::sample::select(vec![GENERIC_READ, GENERIC_WRITE, GENERIC_ALL, 0x1, 0x2, 0x4, 0x100, 0x1_0000, 0x2_0000, 0x4_0000, 0x8_0000, 0x10_0000]), 0..5)
        .prop_map(|bits| bits.into_iter().fold(0, |all, bit| all | bit))
}

proptest! {
    /// 権利を足しても、持つアクセスは減らない。閉じると消えるなら消せる。
    #[test]
    fn more_rights_never_take_access_away(access in mask(), more in mask(), vanishes in any::<bool>()) {
        if let (Some(less), Some(all)) = (rights(access, vanishes), rights(access | more, vanishes)) {
            prop_assert!(less.read <= all.read && less.write <= all.write && less.delete <= all.delete && less.attributes <= all.attributes);
            prop_assert!(less.security.read_control <= all.security.read_control && less.security.write_dac <= all.security.write_dac && less.security.write_owner <= all.security.write_owner);
            prop_assert!(!vanishes || less.delete);
        }
    }

    /// 前に無かったファイルは属性で拒まれず、渡した属性の印になる。CREATE_NEW は属性で拒まない。
    #[test]
    fn marks_decide_refusals_and_the_new_marks(bits in any::<u32>(), flags in any::<u32>(), write in any::<bool>(), how in 1..=5_u32) {
        let marks = Some(Marks::File(Attributes::set(bits)));
        let asked = Asked { how, flags };
        let creating = Asked { how: CREATE_NEW, flags };
        prop_assert!(!refused(None, write, asked));
        prop_assert!(!refused(marks, write, creating));
        prop_assert_eq!(marks_after(marks, false, asked), Some(Attributes::created(flags)));
        prop_assert_eq!(marks_after(marks, true, asked).is_some(), how == CREATE_ALWAYS || how == TRUNCATE_EXISTING);
        prop_assert_eq!(undeletable(None, true, asked), how != OPEN_EXISTING && how != TRUNCATE_EXISTING && flags & READONLY != 0);
        // 属性と旗は、受け取るものどうしを重ねても受け取る。
        prop_assert_eq!(plain_attributes(bits | flags), plain_attributes(bits) && plain_attributes(flags));
    }
}
