//! コントロールの絵を Windows 実機 (guest/ctlpaint.golden) の行と、同じ書き方 (色の字と続く数) で比べる。

use super::{Align, Color, Look, Shape};
use crate::win::cases::User32Case;

/// 色の字 (. 面、W 白、l 明、s 影、d 暗、f 枠、# 文字の色)。
const fn letter(color: Color) -> char {
    match color {
        Color::Face => '.',
        Color::Highlight | Color::Window => 'W',
        Color::Light => 'l',
        Color::Shadow => 's',
        Color::Dark => 'd',
        Color::Frame => 'f',
        Color::Text => '#',
    }
}

/// 行 `y` の、色の字と続く数の並び。
fn row(look: &Look, y: i32) -> String {
    let letters: Vec<char> = (0..look.width).map(|x| letter(look.pixel(x, y))).collect();
    letters.chunk_by(|a, b| a == b).map(|run| format!("{}{}", run.first().copied().unwrap_or(' '), run.len())).collect::<Vec<_>>().join(" ")
}

const PUSH: Look = Look { shape: Shape::Push { default: false }, width: 60, height: 24, text: (0, 12), digit: 6, pressed: false, focus: false };
const CHECK: Look = Look { shape: Shape::Check { checked: true }, width: 81, height: 19, text: (18, 12), digit: 6, pressed: false, focus: false };

#[test]
fn the_push_button_edges() {
    assert_eq!([0, 1, 2, 22, 23].map(|y| row(&PUSH, y)), ["W59 d1", "W1 l57 s1 d1", "W1 l1 .56 s1 d1", "W1 s58 d1", "d60"].map(String::from));
    let pressed = Look { pressed: true, ..PUSH };
    assert_eq!([0, 1, 2, 22, 23].map(|y| row(&pressed, y)), ["d59 W1", "d1 s57 l1 W1", "d1 s1 .56 l1 W1", "d1 l58 W1", "W60"].map(String::from));
    let default = Look { shape: Shape::Push { default: true }, ..PUSH };
    assert_eq!([0, 1, 2, 3, 22, 23].map(|y| row(&default, y)), ["f60", "f1 W57 d1 f1", "f1 W1 l55 s1 d1 f1", "f1 W1 l1 .54 s1 d1 f1", "f1 d58 f1", "f60"].map(String::from));
}

#[test]
fn the_check_box() {
    let rows = ["s12 W1 .68", "s1 d10 l1 W1 .68", "s1 d1 W9 l1 W1 .68", "s1 d1 W7 #1 W1 l1 W1 .68", "s1 d1 W6 #2 W1 l1 W1 .68", "s1 d1 W1 #1 W3 #3 W1 l1 W1 .68", "s1 d1 W1 #2 W1 #3 W2 l1 W1 .68", "s1 d1 W1 #5 W3 l1 W1 .68", "s1 d1 W2 #3 W4 l1 W1 .68"];
    assert_eq!([3, 4, 5, 6, 7, 8, 9, 10, 11].map(|y| row(&CHECK, y)), rows.map(String::from));
    assert_eq!([2, 14, 15, 16].map(|y| row(&CHECK, y)), [".81", "s1 l11 W1 .68", "W13 .68", ".81"].map(String::from));
}

#[test]
fn the_text_places() {
    let text = |align| Look { shape: Shape::Text(align), width: 101, height: 13, text: (66, 12), digit: 6, pressed: false, focus: false };
    assert_eq!([Align::Left, Align::Center, Align::Right].map(|align| text(align).text_at()), [(0, 0), (17, 0), (35, 0)]);
    let push = Look { width: 61, height: 31, text: (12, 12), ..PUSH };
    assert_eq!(push.text_at(), (24, 9));
    assert_eq!(Look { pressed: true, ..push }.text_at(), (25, 10));
    assert_eq!(CHECK.text_at(), (18, 3));
    assert_eq!(Look { text: (24, 16), digit: 8, ..CHECK }.text_at(), (19, 1));
}

#[test]
fn the_focus_rectangles() {
    let push = Look { width: 12, height: 12, focus: true, ..PUSH };
    assert_eq!([3, 4, 5, 8].map(|y| row(&push, y)), ["W1 l1 .2 #1 .1 #1 .1 #1 .1 s1 d1", "W1 l1 .1 #1 .6 s1 d1", "W1 l1 .6 #1 .1 s1 d1", "W1 l1 .1 #1 .1 #1 .1 #1 .2 s1 d1"].map(String::from));
    // 既定の押しボタン (guest/dlgspy.golden の ok.down と ok.leave)。
    let default = Look { shape: Shape::Push { default: true }, focus: true, width: 20, ..PUSH };
    assert_eq!([1, 4, 5, 18, 19].map(|y| row(&default, y)), ["f1 W17 d1 f1", "f1 W1 l1 .2 #1 .1 #1 .1 #1 .1 #1 .1 #1 .1 #1 .1 s1 d1 f1", "f1 W1 l1 .1 #1 .12 s1 d1 f1", "f1 W1 l1 .12 #1 .1 s1 d1 f1", "f1 W1 l1 .1 #1 .1 #1 .1 #1 .1 #1 .1 #1 .1 #1 .2 s1 d1 f1"].map(String::from));
    let held = Look { pressed: true, ..default };
    assert_eq!([0, 1, 2, 4, 5, 22, 23].map(|y| row(&held, y)), ["f20", "f1 s18 f1", "f1 s1 .16 s1 f1", "f1 s1 .3 #1 .1 #1 .1 #1 .1 #1 .1 #1 .1 #1 .2 s1 f1", "f1 s1 .2 #1 .13 s1 f1", "f1 s18 f1", "f20"].map(String::from));
    assert_eq!((default.text_at(), held.text_at()), ((10, 5), (11, 6)));
    let check = Look { focus: true, ..CHECK };
    let dots = |y: i32| (0..check.width).filter(|x| check.pixel(*x, y) == Color::Text && *x > 16).collect::<Vec<_>>();
    assert_eq!([dots(1), dots(2), dots(3), dots(16)], [vec![], (17..=36).filter(|x| x % 2 == 1).collect(), vec![36], (17..=36).filter(|x| x % 2 == 1).collect::<Vec<_>>()]);
}

#[test]
fn unmeasured_looks_are_refused() {
    assert_eq!(CHECK.measured(), Ok(()));
    assert_eq!(Look { focus: true, text: (0, 12), ..CHECK }.measured(), Err(User32Case::UnmeasuredControlFace));
    assert_eq!(Look { text: (64, 12), ..CHECK }.measured(), Err(User32Case::ControlTextLargerThanControl));
    assert_eq!(Look { digit: 7, ..CHECK }.measured(), Err(User32Case::UnmeasuredControlFace));
}
