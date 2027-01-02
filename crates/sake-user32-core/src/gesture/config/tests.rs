//! ジェスチャーの設定の性質。

use proptest::prelude::*;

use sake_winapi::args::{Hwnd, Number};
use sake_winapi::guest::Ptr;

use super::{Config, Seen, set_gesture_config};
use crate::gesture::{Rotation, View};
use crate::testing::{guest_of, memory_at, no_strays, windows_of};

proptest! {
    /// 受ける設定は、受けると止めるが重ならず、番号の旗だけを持つ。
    #[test]
    fn one_config_takes_only_its_own_flags(id in 0..10u32, want in 0..64u32, block in 0..64u32) {
        let config = Config { id, want, block };
        if config.accepted() {
            prop_assert!(id < 8 && want & block == 0);
            prop_assert!(want | block <= 0x1F);
            prop_assert!(id != 0 || want | block == 1);
        }
    }
}

proptest! {
    /// 並びは番号を一度ずつだけ受け、二つ以上なら「全て」を受けない。
    #[test]
    fn a_list_takes_each_id_once(id in 0..8u32, count in 1..4u32) {
        let config = Config { id, want: 0, block: 0 };
        let first = Seen::default().with(config, count);
        prop_assert_eq!(first.is_some(), id != 0);
        if let Some(seen) = first {
            prop_assert_eq!(seen.with(config, count), None);
        }
    }

    /// 読んだ設定で答える。
    #[test]
    fn a_config_list_is_answered_from_memory(id in 0..10u32, known in any::<bool>()) {
        let hwnd = Hwnd(0x1001_0000);
        let windows = windows_of(&[(hwnd, 1)]);
        let mut memory = memory_at(0x100, &[id, 0, 0]);
        let mut rotation = Rotation::default();
        let view = View { windows: &windows, strays: no_strays(), screen: sake_geom::Size { width: 1024, height: 768 }, rotation: &mut rotation, guest: guest_of(&mut memory) };
        let asked = if known { hwnd } else { Hwnd(2) };
        let answer = set_gesture_config(view, (asked, Number(0), Number(1), Ptr::new(0x100), Number(12)));
        let taken = known && (1..8).contains(&id);
        prop_assert!(matches!(answer, Ok(answer) if answer.value == u32::from(taken)));
    }
}
