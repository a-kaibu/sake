//! 視覚スタイルの部品の表の引き方の Kani の検証。

use super::{Class, class_of, sprite};

/// 任意の部品と状態: 絵があるのは、部品 2 の状態 1〜8 と部品 3 の状態 1〜12 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn uxtheme_button_sprites() {
    let (part, state): (u32, u32) = (kani::any(), kani::any());
    let known = part == 2 && (1..=8).contains(&state) || part == 3 && (1..=12).contains(&state);
    assert_eq!(sprite(part, state).is_some(), known);
}

/// 任意の六文字: 大文字と小文字まで同じ "Button" だけがボタン。
#[kani::proof]
#[kani::unwind(13)]
fn uxtheme_known_classes() {
    let name: [u16; 6] = kani::any();
    let button = name == [0x42, 0x75, 0x74, 0x74, 0x6F, 0x6E];
    assert_eq!(class_of(&name), button.then_some(Class::Button));
}

/// 閉じられるのはボタンのハンドルを開いているときだけで、回数が一つ減る。任意の回数とハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn uxtheme_closed() {
    let (buttons, theme): (u32, u32) = kani::any();
    match super::closed(buttons, theme) {
        Some(left) => assert!(theme == 0x0001_0001 && buttons != 0 && left == buttons - 1),
        None => assert!(theme != 0x0001_0001 || buttons == 0),
    }
}
