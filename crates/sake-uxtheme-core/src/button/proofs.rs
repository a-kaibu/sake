//! 視覚スタイルの部品の表の引き方の Kani の検証。

use super::{Class, Open, Theme, class_of, sprite};

/// 任意の部品と状態: 絵があるのは、部品 2 の状態 1〜8 と部品 3 の状態 1〜12 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn uxtheme_button_sprites() {
    let (part, state): (u32, u32) = (kani::any(), kani::any());
    let known = part == 2 && (1..=8).contains(&state) || part == 3 && (1..=12).contains(&state);
    assert_eq!(sprite(part, state).is_some(), known);
}

/// 任意の六文字: 大文字と小文字まで同じ "Button" だけがボタン。任意の八文字: "Progress" だけが進み具合の棒、"SakeNone" だけが無いクラス。
#[kani::proof]
#[kani::unwind(17)]
fn uxtheme_known_classes() {
    let name: [u16; 6] = kani::any();
    let button = name == [0x42, 0x75, 0x74, 0x74, 0x6F, 0x6E];
    assert_eq!(class_of(&name), button.then_some(Class::Themed(Theme::Button)));
    let name: [u16; 8] = kani::any();
    let known = match name {
        [0x50, 0x72, 0x6F, 0x67, 0x72, 0x65, 0x73, 0x73] => Some(Class::Themed(Theme::Progress)),
        [0x53, 0x61, 0x6B, 0x65, 0x4E, 0x6F, 0x6E, 0x65] => Some(Class::Missing),
        _ => None,
    };
    assert_eq!(class_of(&name), known);
}

/// 閉じられるのはそのクラスを開いているときだけで、そのクラスの回数だけが一つ減る。任意の回数とハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn uxtheme_closed() {
    let open = Open { buttons: kani::any(), bars: kani::any() };
    let theme: u32 = kani::any();
    match super::closed(open, theme) {
        Some((Theme::Button, left)) => assert!(theme == 0x0001_0001 && open.buttons != 0 && left == Open { buttons: open.buttons - 1, ..open }),
        Some((Theme::Progress, left)) => assert!(theme == 0x0001_0002 && open.bars != 0 && left == Open { bars: open.bars - 1, ..open }),
        None => assert!((theme != 0x0001_0001 || open.buttons == 0) && (theme != 0x0001_0002 || open.bars == 0)),
    }
}
