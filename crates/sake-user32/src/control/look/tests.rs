//! コントロールの絵の並びの試験 (画素の全体は guest/dxmenu.golden と guest/ctlpaint.golden)。

use super::{Align, Color, Label, Look, Mnemonic, Paints, check_text, edge, mnemonic, ops, rgb};
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, TextSize};
use sake_gdi32::surface::Area;
use crate::control::look::Shown;

#[test]
fn the_edge_gives_the_corners_to_the_lower_right() {
    let mut ops = Vec::new();
    edge(&mut ops, Area { left: 0, top: 0, right: 4, bottom: 3 }, Color::Hilight3d, Color::DarkShadow3d);
    let mut drawn = [[None; 4]; 3];
    for op in &ops {
        let Op::Fill(area, color) = op else { panic!("縁は色の塗りだけ") };
        for (row, line) in (0i64..).zip(&mut drawn) {
            for (column, slot) in (0i64..).zip(line) {
                if (area.top..area.bottom).contains(&row) && (area.left..area.right).contains(&column) {
                    *slot = Some(*color);
                }
            }
        }
    }
    let (lit, dark) = (Some(rgb(Color::Hilight3d)), Some(rgb(Color::DarkShadow3d)));
    assert_eq!(drawn, [[lit, lit, lit, dark], [lit, None, None, dark], [dark, dark, dark, dark]]);
}

#[test]
fn ampersands_mark_the_next_letter() {
    let of = |text: &[u8]| mnemonic(text, |byte| byte >= 0x81);
    let expect = |text: &[u8], marked| Mnemonic { text: text.to_vec(), marked };
    assert_eq!(of(b"Start &game"), expect(b"Start game", Some((6, 7))));
    assert_eq!(of(b"A && B"), expect(b"A & B", None));
    assert_eq!(of(b"Close"), expect(b"Close", None));
    assert_eq!(of(b"&\x83\x51x"), expect(b"\x83\x51x", Some((0, 2))));
    assert_eq!(of(b"end&"), expect(b"end", None));
}

/// 幅 `width`、高さ 12 の文字。
fn label(width: i64) -> Label {
    Label { text: if width == 0 { Vec::new() } else { b"x".to_vec() }, size: TextSize { width, height: 12, ascent: 10 }, underline: None }
}

/// 背景のブラシが COLOR_3DFACE、文字が黒の絵の並び。
fn drawn(look: Look, size: (u32, u32), text: i64) -> Vec<Op> {
    ops(look, size, &label(text), Paints { brush: Hgdi(1), text: rgb(Color::WindowText) })
}

/// 行 `y` を、色の字 (. 面、W 白、l 明、s 影、d 暗、f 枠、# 点と印) と続く数で書いたもの (guest/ctlpaint.golden の行と同じ書き方)。文字は書かない。
fn row(ops: &[Op], width: i64, y: i64) -> String {
    let inside = |area: &Area, x: i64| (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y);
    let letters: Vec<char> = (0..width).map(|x| {
        let mut letter = ' ';
        for op in ops {
            match op {
                Op::Brush(area, _) if inside(area, x) => letter = '.',
                Op::Fill(area, color) if inside(area, x) => {
                    let named = [(Color::Face3d, '.'), (Color::Hilight3d, 'W'), (Color::Light3d, 'l'), (Color::Shadow3d, 's'), (Color::DarkShadow3d, 'd'), (Color::WindowFrame, 'f'), (Color::WindowText, '#')];
                    letter = named.into_iter().find(|(name, _)| rgb(*name) == *color).unwrap().1;
                }
                Op::Dots(area, _) => {
                    let edge = x == area.left || x.wrapping_add(1) == area.right || y == area.top || y.wrapping_add(1) == area.bottom;
                    if inside(area, x) && edge && (x ^ y) & 1 == 1 {
                        letter = '#';
                    }
                }
                Op::Brush(..) | Op::Fill(..) | Op::Opaque(..) | Op::Picture(..) | Op::Sliced(..) | Op::Text(..) | Op::Within(..) | Op::Invert(_) | Op::Bitmap(..) => {}
            }
        }
        letter
    }).collect();
    letters.chunk_by(|a, b| a == b).map(|run| format!("{}{}", run[0], run.len())).collect::<Vec<_>>().join(" ")
}

/// 絵の文字の左上。
fn text_at(look: Look, size: (u32, u32), text: i64) -> (i64, i64) {
    drawn(look, size, text).iter().find_map(|op| if let Op::Text(at, ..) = op { Some(*at) } else { None }).unwrap()
}

const fn push(default: bool, pressed: bool, focused: bool) -> Look {
    Look::Push { default, shown: Shown { checked: None, pressed, focused }, enabled: true }
}

const fn check(focused: bool) -> Look {
    Look::Check { shown: Shown { checked: Some(true), pressed: false, focused }, enabled: true, left: 18 }
}

#[test]
fn the_push_button_edges() {
    let rows = |look, at: &[i64]| at.iter().map(|y| row(&drawn(look, (60, 24), 0), 60, *y)).collect::<Vec<_>>();
    assert_eq!(rows(push(false, false, false), &[0, 1, 2, 22, 23]), ["W59 d1", "W1 l57 s1 d1", "W1 l1 .56 s1 d1", "W1 s58 d1", "d60"]);
    assert_eq!(rows(push(false, true, false), &[0, 1, 2, 22, 23]), ["d59 W1", "d1 s57 l1 W1", "d1 s1 .56 l1 W1", "d1 l58 W1", "W60"]);
    assert_eq!(rows(push(true, false, false), &[0, 1, 2, 3, 22, 23]), ["f60", "f1 W57 d1 f1", "f1 W1 l55 s1 d1 f1", "f1 W1 l1 .54 s1 d1 f1", "f1 d58 f1", "f60"]);
}

#[test]
fn the_check_box() {
    let ops = drawn(check(false), (81, 19), 0);
    let marks = ["s12 W1 .68", "s1 d10 l1 W1 .68", "s1 d1 W9 l1 W1 .68", "s1 d1 W7 #1 W1 l1 W1 .68", "s1 d1 W6 #2 W1 l1 W1 .68", "s1 d1 W1 #1 W3 #3 W1 l1 W1 .68", "s1 d1 W1 #2 W1 #3 W2 l1 W1 .68", "s1 d1 W1 #5 W3 l1 W1 .68", "s1 d1 W2 #3 W4 l1 W1 .68"];
    assert_eq!((3..12).map(|y| row(&ops, 81, y)).collect::<Vec<_>>(), marks);
    assert_eq!([2, 14, 15, 16].map(|y| row(&ops, 81, y)), [".81", "s1 l11 W1 .68", "W13 .68", ".81"]);
}

#[test]
fn the_text_places() {
    assert_eq!([Align::Left, Align::Center, Align::Right].map(|align| text_at(Look::Text(align), (101, 13), 66)), [(0, 0), (17, 0), (35, 0)]);
    assert_eq!([false, true].map(|pressed| text_at(push(false, pressed, false), (61, 31), 12)), [(24, 9), (25, 10)]);
    assert_eq!(text_at(check(false), (81, 19), 12), (18, 3));
    assert_eq!([6, 8].map(check_text), [18, 19]);
}

#[test]
fn the_focus_rectangles() {
    let ops = drawn(push(false, false, true), (12, 12), 0);
    assert_eq!([3, 4, 5, 8].map(|y| row(&ops, 12, y)), ["W1 l1 .2 #1 .1 #1 .1 #1 .1 s1 d1", "W1 l1 .1 #1 .6 s1 d1", "W1 l1 .6 #1 .1 s1 d1", "W1 l1 .1 #1 .1 #1 .1 #1 .2 s1 d1"]);
    let area = drawn(check(true), (81, 19), 18).into_iter().find_map(|op| if let Op::Dots(area, _) = op { Some(area) } else { None });
    assert_eq!(area, Some(Area { left: 17, top: 2, right: 37, bottom: 17 }));
}
