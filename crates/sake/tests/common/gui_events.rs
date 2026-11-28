//! GUI のゲスト (guest/gui.c) が応じる、無作為なホストの入力 (gui.rs と session.rs が使う)。

use proptest::prelude::*;
use sake::host::{Button, InputEvent, Scan, Vk};

/// ゲストの窓の中への移動、左右のボタン、ゲストが応じるキー ('G'・'A'・'S')。
pub fn event() -> impl Strategy<Value = InputEvent> {
    let button = prop_oneof![Just(Button::Left), Just(Button::Right)];
    prop_oneof![
        (100i32..260, 100i32..220).prop_map(|(x, y)| InputEvent::Move { x, y }),
        (button, any::<bool>()).prop_map(|(button, down)| InputEvent::Button { button, down }),
        (prop_oneof![Just(b'G'), Just(b'A'), Just(b'S')], any::<bool>()).prop_map(|(vk, down)| InputEvent::Key { vk: Vk(vk), scan: Scan { code: 0x22, extended: false }, down }),
    ]
}
