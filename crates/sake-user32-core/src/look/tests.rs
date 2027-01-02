//! コントロールの絵の並びの試験 (画素の全体は guest/dxmenu.golden と guest/ctlpaint.golden)。

use sake_geom::Point;
use proptest::prelude::*;
use sake_gdi32_core::look::TextSize;
use sake_geom::Size;
use sake_raster::color::Rgb;
use sake_raster::gdi::region::Area;

use super::{Align, Along, Color, Draw, Ink, Label, Look, Mark, Mnemonic, Paints, Reach, Shown, Slack, caret_area, check_text, chosen_area, edge, middle, mnemonic, ops, paragraph, progress_length, progress_ops, rich_frame, static_edge};

/// DC の文字の色。
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };

#[test]
fn the_edge_gives_the_corners_to_the_lower_right() {
    let mut ops: Vec<Draw<u32>> = Vec::new();
    edge(&mut ops, Area { left: 0, top: 0, right: 4, bottom: 3 }, Color::Hilight3d, Color::DarkShadow3d);
    let mut drawn = [[None; 4]; 3];
    for op in &ops {
        let Draw::Fill(area, color) = op else { panic!("縁は色の塗りだけ") };
        for (row, line) in (0i64..).zip(&mut drawn) {
            for (column, slot) in (0i64..).zip(line) {
                if (area.top..area.bottom).contains(&row) && (area.left..area.right).contains(&column) {
                    *slot = Some(*color);
                }
            }
        }
    }
    let (lit, dark) = (Some(Ink::System(Color::Hilight3d)), Some(Ink::System(Color::DarkShadow3d)));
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
fn drawn(look: Look<u32>, size: (u32, u32), text: i64) -> Vec<Draw<u32>> {
    ops(look, Size { width: size.0, height: size.1 }, &label(text), Paints { brush: 1u32, text: BLACK })
}

/// 行 `y` を、色の字 (. 面、W 白、l 明、s 影、d 暗、f 枠、# 点と印) と続く数で書いたもの (guest/ctlpaint.golden の行と同じ書き方)。文字は書かない。
fn row(ops: &[Draw<u32>], width: i64, y: i64) -> String {
    let inside = |area: &Area, x: i64| (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y);
    let letters: Vec<char> = (0..width).map(|x| {
        let mut letter = ' ';
        for op in ops {
            match op {
                Draw::Brush(area, _) if inside(area, x) => letter = '.',
                Draw::Fill(area, color) if inside(area, x) => {
                    let named = [(Color::Face3d, '.'), (Color::Hilight3d, 'W'), (Color::Window, 'W'), (Color::Light3d, 'l'), (Color::Shadow3d, 's'), (Color::DarkShadow3d, 'd'), (Color::WindowFrame, 'f'), (Color::WindowText, '#')];
                    letter = named.into_iter().find(|(name, _)| Ink::System(*name) == *color).unwrap().1;
                }
                Draw::Dots(area, _) => {
                    let edge = x == area.left || x.wrapping_add(1) == area.right || y == area.top || y.wrapping_add(1) == area.bottom;
                    if inside(area, x) && edge && (x ^ y) & 1 == 1 {
                        letter = '#';
                    }
                }
                Draw::Brush(..) | Draw::Fill(..) | Draw::Text(..) | Draw::Bitmap(..) | Draw::Within(_) => {}
            }
        }
        letter
    }).collect();
    letters.chunk_by(|a, b| a == b).map(|run| format!("{}{}", run[0], run.len())).collect::<Vec<_>>().join(" ")
}

/// 絵の文字の左上。
fn text_at(look: Look<u32>, size: (u32, u32), text: i64) -> (i64, i64) {
    drawn(look, size, text).iter().find_map(|op| if let Draw::Text(at, ..) = op { Some((at.x, at.y)) } else { None }).unwrap()
}

const fn push(default: bool, pressed: bool, focused: bool) -> Look<u32> {
    Look::Push { default, shown: Shown { checked: None, pressed, focused }, enabled: true }
}

const fn check(focused: bool) -> Look<u32> {
    Look::Check { mark: Mark::Tick, shown: Shown { checked: Some(true), pressed: false, focused }, enabled: true, left: 18 }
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
    let area = drawn(check(true), (81, 19), 18).into_iter().find_map(|op| if let Draw::Dots(area, _) = op { Some(area) } else { None });
    assert_eq!(area, Some(Area { left: 17, top: 2, right: 37, bottom: 17 }));
}

/// 矩形 `area` が `whole` の中にあるか。
fn within(area: Area, whole: Area) -> bool {
    area.left >= whole.left && area.top >= whole.top && area.right <= whole.right && area.bottom <= whole.bottom
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 進み具合の棒は右端の 1 画素に届かず、位置が進めば縮まない。
    #[test]
    fn the_progress_grows_with_the_position(room in 1u32..5000, low in -1000i32..1000, span in 1i32..1000, first in -2000i32..2000, step in 0i32..1000) {
        let high = low.saturating_add(span);
        let at = |pos| progress_length(room, Reach { low, high, pos });
        prop_assert!(at(first) <= at(first.saturating_add(step)));
        prop_assert!((0..i64::from(room)).contains(&at(first)));
    }

    /// 進み具合の棒の塗りはクライアントの縁の 1 内側にあり、長さが無ければ地だけ。
    #[test]
    fn the_progress_is_drawn_inside_the_edge(width in 2u32..500, height in 2u32..100, length in -5i64..500) {
        let drawn = progress_ops::<u32>(Size { width, height }, length);
        let whole = Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) };
        prop_assert_eq!(drawn.first(), Some(&Draw::Fill(whole, Ink::System(Color::Face3d))));
        let bar = Area { left: 1, top: 1, right: length.saturating_add(1), bottom: i64::from(height).saturating_sub(1) };
        prop_assert_eq!(drawn.get(1).cloned(), (length > 0).then_some(Draw::Fill(bar, Ink::System(Color::Highlight))));
    }

    /// ウィンドウの縁は矩形の中にだけ描く。
    #[test]
    fn the_frames_stay_inside(left in -100i64..100, top in -100i64..100, width in 6i64..100, height in 6i64..100) {
        let whole = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        for draw in static_edge::<u32>(whole).into_iter().chain(rich_frame(whole)) {
            prop_assert!(matches!(draw, Draw::Fill(area, _) if within(area, whole)));
        }
    }

    /// 選んだ文字の背景は文字より 1 広く、キャレットは幅 1 で、どちらも行の高さ。
    #[test]
    fn the_selection_and_the_caret_follow_the_text(left in 0i64..100, width in 0i64..500, before in 0i64..500) {
        prop_assert_eq!(chosen_area(&label(width), Point { x: left, y: left }), Area { left, top: left, right: left.saturating_add(width).saturating_add(1), bottom: left.saturating_add(12) });
        let at = left.saturating_add(before);
        let size = TextSize { width, height: 12, ascent: 10 };
        prop_assert_eq!(caret_area(size, Along { at: Point { x: left, y: left }, before }), Area { left: at, top: left, right: at.saturating_add(1), bottom: left.saturating_add(12) });
    }

    /// 真ん中に置いた箱の左上の位置は、文字の寄せでも余りの半分。
    #[test]
    fn the_text_is_aligned_within_the_control(width in 0u32..500, text in 1i64..200) {
        let spare = i64::from(width).saturating_sub(text);
        let want = [(Align::Left, 0), (Align::Center, middle(Slack { room: i64::from(width), size: text })), (Align::Right, spare)];
        for (align, left) in want {
            prop_assert_eq!(text_at(Look::Text(align), (width, 13), text), (left, 0));
        }
    }

    /// どの高さと文字の幅のボタンでも、フォーカスの点線はコントロールの中に収まる。
    #[test]
    fn the_focus_of_a_check_box_stays_inside(width in 20u32..300, height in 14u32..80, text in 1i64..400) {
        let whole = Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) };
        for draw in drawn(check(true), (width, height), text) {
            if let Draw::Dots(area, _) = draw {
                prop_assert!(within(area, whole));
            }
        }
    }

    /// & の無い文字はそのままで、下線は無い。& を二つ続けた所は一つの & になる。
    #[test]
    fn plain_text_has_no_mark(parts in proptest::collection::vec("[a-z]{0,5}", 1..5)) {
        let plain = parts.concat();
        prop_assert_eq!(mnemonic(plain.as_bytes(), |_| false), Mnemonic { text: plain.into_bytes(), marked: None });
        prop_assert_eq!(mnemonic(parts.join("&&").as_bytes(), |_| false), Mnemonic { text: parts.join("&").into_bytes(), marked: None });
    }

    /// チェック ボックスの文字は、箱と 2 の隙間と「0」の幅の半分だけ右。
    #[test]
    fn the_check_text_follows_the_box(digit in 0i64..200) {
        prop_assert_eq!(check_text(digit), digit.checked_div(2).map_or(0, |half| half.saturating_add(15)));
    }

    /// 折り返した固定文は、塗りの後に、下の端より上の行だけを順に書く。
    #[test]
    fn the_paragraph_writes_the_rows_above_the_bottom(tops in proptest::collection::vec(0i64..100, 0..8), height in 1i64..100) {
        let whole = Area { left: 0, top: 0, right: 100, bottom: height };
        let rows: Vec<(i64, Label)> = tops.iter().map(|top| (*top, label(10))).collect();
        let drawn = paragraph(Align::Left, whole, &rows, Paints { brush: 1u32, text: BLACK });
        prop_assert_eq!(drawn.first(), Some(&Draw::Brush(whole, 1)));
        let written: Vec<i64> = drawn.iter().filter_map(|draw| if let Draw::Text(at, ..) = draw { Some(at.y) } else { None }).collect();
        prop_assert_eq!(written, tops.into_iter().filter(|top| *top < height).collect::<Vec<_>>());
    }
}
