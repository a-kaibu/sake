//! DefDlgProc の性質の試験。

use proptest::prelude::*;

use super::{first_tab_stop, initial_focus};
use crate::dialog::fake::{DIALOG, Fake, child};

proptest! {
    /// WS_TABSTOP と WS_VISIBLE の子があれば、並びで最初のもの。
    #[test]
    fn the_first_tab_stop_is_the_first_visible_one(count in 1_u32..5, at in 0_u32..5) {
        let mut fake = Fake::new(count);
        let stop = child(at.rem_euclid(count));
        fake.windows.get_mut(stop).unwrap().style |= 0x0001_0000;
        prop_assert_eq!(first_tab_stop(&fake.windows, DIALOG), Some(stop));
    }

    #[test]
    fn without_a_tab_stop_the_first_child_takes_the_focus(count in 1_u32..5) {
        let mut fake = Fake::new(count);
        prop_assert_eq!(initial_focus(&fake.windows, DIALOG), Some(child(0)));
        fake.windows.get_mut(child(0)).unwrap().style |= 0x0800_0000;
        prop_assert_eq!(initial_focus(&fake.windows, DIALOG), None);
        fake.windows.get_mut(child(0)).unwrap().style = 0x0001_0000;
        prop_assert_eq!(initial_focus(&fake.windows, DIALOG), None);
    }
}
