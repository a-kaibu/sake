//! DM_SETDEFID の性質の試験。

use proptest::prelude::*;

use super::{root, set};
use crate::dialog::end::Act;
use crate::dialog::fake::{DIALOG, Fake, child};
use crate::dialog::navigate::Follow;

proptest! {
    /// ダイアログの子の中からは、そのダイアログが一番外。
    #[test]
    fn the_outermost_dialog_is_found(count in 1_u32..5, at in 0_u32..5) {
        let fake = Fake::new(count);
        prop_assert_eq!(root(&fake.windows, &fake, child(at.rem_euclid(count))), DIALOG);
        prop_assert_eq!(root(&fake.windows, &fake, DIALOG), DIALOG);
    }

    /// 番号の子があれば、初めの段はその子への問い。
    #[test]
    fn a_numbered_child_is_asked_first(count in 2_u32..5, at in 1_u32..5) {
        let id = at.rem_euclid(count);
        let mut fake = Fake::new(count);
        let acts = set(&mut fake, DIALOG, id).unwrap();
        let asked = matches!(acts.as_slice(), [Act::Ask { hwnd, .. }, Act::Follow(Follow::Retarget { .. })] if *hwnd == child(id));
        prop_assert!(asked);
    }
}
