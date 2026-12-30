//! ホットキーの登録の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{HotKeyId, Modifiers, View, VirtualKey, register_hot_key, unregister_hot_key};
use crate::hotkey::HotKeys;
use crate::testing::{thread_of, windows_of};

proptest! {
    /// 同じキーの組は一つしか登録できず、取り消すとまた登録できる。取り消しの二度目は FALSE。
    #[test]
    fn a_key_chord_is_held_once(id in 0u32..4, vk in 0u32..256, own in any::<bool>()) {
        let windows = windows_of(&[(Hwnd(8), 1)]);
        let mut hot_keys = HotKeys::default();
        let hwnd = Hwnd(if own { 8 } else { 0 });
        let mut call = |register: bool| {
            let view = View { windows: &windows, thread: thread_of(1), hot_keys: &mut hot_keys };
            let answer = if register {
                register_hot_key(view, (hwnd, HotKeyId(id), Modifiers(1), VirtualKey(vk)))
            } else {
                unregister_hot_key(view, (hwnd, HotKeyId(id)))
            };
            answer.ok().map(|answer| answer.value)
        };
        let answers = [call(true), call(true), call(false), call(false), call(true)];
        prop_assert_eq!(answers, [Some(1), Some(0), Some(1), Some(0), Some(1)]);
    }
}
