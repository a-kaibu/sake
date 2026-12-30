use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::{View, is_touch_window, register_touch_window, unregister_touch_window};
use crate::testing::{guest_of, memory_at, no_strays, windows_of};

proptest! {
    /// 受ける旗は後の登録で置き換わり、除けば無くなる。
    #[test]
    fn a_registration_replaces_the_flags(first in prop::sample::select(vec![0u32, 2]), second in prop::sample::select(vec![0u32, 2])) {
        let windows = windows_of(&[(Hwnd(0x1001_0000), 1)]);
        let mut touches = BTreeMap::new();
        let mut memory = BTreeMap::new();
        for flags in [first, second] {
            let view = View { windows: &windows, strays: no_strays(), touches: &mut touches, guest: guest_of(&mut memory) };
            prop_assert!(register_touch_window(view, (Hwnd(0x1001_0000), Flags(flags))) == Ok(Answer::new(TRUE)));
        }
        prop_assert!(touches.get(&Hwnd(0x1001_0000)) == Some(&second));
        let view = View { windows: &windows, strays: no_strays(), touches: &mut touches, guest: guest_of(&mut memory) };
        prop_assert!(unregister_touch_window(view, (Hwnd(0x1001_0000),)) == Ok(Answer::new(TRUE)));
        prop_assert!(touches.is_empty());
    }

    /// 登録の無いウィンドウは受け取り先に触れない。
    #[test]
    fn only_a_registered_window_is_told(flags in any::<u32>(), registered in any::<bool>()) {
        let windows = windows_of(&[(Hwnd(0x1001_0000), 1)]);
        let mut touches = BTreeMap::new();
        if registered {
            touches.insert(Hwnd(0x1001_0000), flags);
        }
        let mut memory = memory_at(0x100, &[]);
        let view = View { windows: &windows, strays: no_strays(), touches: &mut touches, guest: guest_of(&mut memory) };
        let answer = is_touch_window(view, (Hwnd(0x1001_0000), Va::new(0x100)));
        let told = if registered { TRUE } else { FALSE };
        prop_assert!(answer == Ok(Answer::new(told)));
        let first = if registered { flags.to_le_bytes()[0] } else { 0xAA };
        prop_assert!(memory.get(&0x100).copied() == Some(first));
    }
}
