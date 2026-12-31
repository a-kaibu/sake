//! ダイアログの普通の一覧の性質の試験。

use proptest::prelude::*;

use sake_gdi32_core::surface::Area;
use sake_geom::{Point, Size};

use super::{Key, Line, ListBox, Row, Rows, Scene, Scrolled, Standard, Stroke, Thumb, bar_area, bar_paint, has_bar, item_rect, point_row, relative_area, scroll_bar, strokes, thumb, with_bar};
use sake_geom::Rect;

fn filled(count: usize) -> ListBox {
    let mut list = ListBox::default();
    for at in 0..count {
        list.insert(None, vec![b'a'.wrapping_add(u8::try_from(at % 26).unwrap_or(0))]);
    }
    list
}

fn key() -> impl Strategy<Value = Key> {
    prop_oneof![Just(Key::Up), Just(Key::Down), Just(Key::PageUp), Just(Key::PageDown), Just(Key::Home), Just(Key::End)]
}

proptest! {
    /// 印は選んだ項目、無ければ一番上の行。
    #[test]
    fn the_marked_row_follows_the_selection(count in 0usize..30, chosen in proptest::option::of(0usize..30), rows in 1usize..12) {
        let mut list = filled(count);
        list.select(chosen, rows);
        prop_assert_eq!(list.marked(), list.selected().unwrap_or(list.top()));
    }

    /// 足しても選んだ項目は同じ項目で、外れた番号は何も変えない。
    #[test]
    fn insertion_keeps_the_selected_item(count in 1usize..30, chosen in 0usize..30, at in 0usize..40) {
        let mut list = filled(count);
        list.select(Some(chosen.checked_rem(count).unwrap_or(0)), 5);
        let before = list.clone();
        let text = before.items().get(chosen.checked_rem(count).unwrap_or(0)).map(|item| item.text.clone());
        if let Some(placed) = list.insert(Some(at), b"new".to_vec()) {
            prop_assert_eq!(placed, at);
            prop_assert_eq!(list.selected().and_then(|now| list.items().get(now)).map(|item| item.text.clone()), text);
        } else {
            prop_assert_eq!(list, before);
        }
    }

    /// 消した項目の選びは無くなり、他の選びは同じ項目のまま。先頭は入り切る所まで戻る。
    #[test]
    fn deletion_keeps_or_drops_the_selection(count in 1usize..30, chosen in 0usize..30, at in 0usize..40, rows in 1usize..12) {
        let mut list = filled(count);
        list.select(Some(chosen.checked_rem(count).unwrap_or(0)), rows);
        let before = list.clone();
        if let Some(left) = list.delete(at, Rows(rows)) {
                prop_assert_eq!(left, count.saturating_sub(1));
                prop_assert_eq!(list.selected().is_none(), at == chosen.checked_rem(count).unwrap_or(0));
                prop_assert!(list.top() <= left.saturating_sub(rows));
        } else {
            prop_assert_eq!(list, before);
        }
    }

    /// データは足した項目のもので、無い番号は受けない。
    #[test]
    fn data_belongs_to_an_item(count in 0usize..30, at in 0usize..40, data in any::<u32>()) {
        let mut list = filled(count);
        prop_assert_eq!(list.set_data(at, data), at < count);
        prop_assert_eq!(list.items().get(at).map(|item| item.data), (at < count).then_some(data));
    }

    /// 選んだ項目は見える行にあり、無い番号は何も変えない。
    #[test]
    fn the_selected_item_is_visible(count in 0usize..40, moves in proptest::collection::vec(0usize..50, 0..8), rows in 1usize..12) {
        let mut list = filled(count);
        for at in moves {
            let before = list.clone();
            if list.select(Some(at), rows) {
                prop_assert!(list.top() <= at && at < list.top().saturating_add(rows));
            } else {
                prop_assert_eq!(&list, &before);
            }
        }
    }

    /// キーの移る先は一覧の中にあり、空の一覧は動かない。
    #[test]
    fn keys_stay_inside_the_list(count in 0usize..30, chosen in proptest::option::of(0usize..30), pressed in key(), rows in 1usize..12) {
        let mut list = filled(count);
        list.select(chosen, rows);
        if let Some(to) = list.moved(pressed, rows) {
            prop_assert!(to < count);
        } else {
            prop_assert_eq!(count, 0);
        }
    }

    /// 打った字の項目は、その字で始まる。
    #[test]
    fn a_typed_letter_finds_the_next_item(count in 0usize..60, typed in b'a'..=b'z') {
        let list = filled(count);
        let found = list.found(typed.to_ascii_uppercase());
        prop_assert_eq!(found.is_some(), list.items().iter().any(|item| item.text.first() == Some(&typed)));
        prop_assert!(found.and_then(|at| list.items().get(at)).is_none_or(|item| item.text.first() == Some(&typed)));
    }

    /// 行の高さの座標は、その行の項目に戻る。
    #[test]
    fn a_row_maps_back_to_its_item(count in 0usize..30, row in 0u32..40, inside in 0u32..16) {
        let list = filled(count);
        let y = row.saturating_mul(16).saturating_add(inside);
        prop_assert_eq!(list.at(y, Line(16)), usize::try_from(row).ok().filter(|at| *at < count));
        prop_assert_eq!(list.at(y, Line(0)), None);
    }
}

#[test]
fn virtual_keys_move_the_list() {
    let moves: Vec<_> = (0x20..=0x29).map(Key::from_vk).collect();
    assert_eq!(moves, [None, Some(Key::PageUp), Some(Key::PageDown), Some(Key::End), Some(Key::Home), Some(Key::Up), Some(Key::Up), Some(Key::Down), Some(Key::Down), None]);
}

#[test]
fn an_add_that_first_overflows_still_clears_the_error() {
    let mut list = Standard::new(16, true);
    let mut clears = Vec::new();
    for _ in 0..14 {
        list.list.insert(None, b"x".to_vec());
        clears.push(list.added(11));
    }
    let expected: Vec<bool> = (1..=14).map(|count| (3..=12).contains(&count)).collect();
    assert_eq!(clears, expected);
    list.reset();
    assert!(list.list.items().is_empty());
    for _ in 0..3 {
        list.list.insert(None, b"x".to_vec());
    }
    assert!(list.added(11));
}

#[test]
fn rows_are_whole_lines() {
    let mut list = Standard::new(16, true);
    assert_eq!((list.rows(176), list.rows(175), Standard::new(0, true).rows(175)), (11, 10, 0));
    for _ in 0..12 {
        list.list.insert(None, b"x".to_vec());
    }
    assert!(list.overflows(11) && !list.overflows(12));
    list.scrolls = false;
    assert!(!list.overflows(11));
}

proptest! {
    /// つまみは矢印の間にあり、塗りは棒の中に収まる。
    #[test]
    fn the_thumb_stays_between_the_arrows(height in 0u32..600, total in 0usize..200, page in 1usize..40, first in 0usize..200) {
        let bar = Area::at(Point { x: 3, y: 5 }, Size { width: 17, height: i64::from(height) });
        let scrolled = Scrolled { total, page, first };
        let found = thumb(height, scrolled);
        if let Some(Thumb { top, length }) = found {
            prop_assert!(total > page && top >= 17 && top.saturating_add(length) <= height.saturating_sub(17).saturating_add(1));
        } else {
            prop_assert!(total <= page || height < 34);
        }
        if bar.bottom.saturating_sub(bar.top) == i64::from(height) {
            prop_assert_eq!(scroll_bar(bar, scrolled), bar_paint(bar, found));
        }
        for (area, _) in bar_paint(bar, found) {
            prop_assert!(area.left >= bar.left && area.right <= bar.right && area.top >= bar.top && area.bottom <= bar.bottom);
        }
    }
}

#[test]
fn an_item_rect_is_a_whole_row() {
    let size = Size { width: 252, height: 16 };
    assert_eq!(item_rect(Row { index: 3, top: 1 }, size), Some(Rect { left: 0, top: 32, right: 252, bottom: 48 }));
    assert_eq!(item_rect(Row { index: 0, top: 1 }, size), Some(Rect { left: 0, top: -16, right: 252, bottom: 0 }));
    assert_eq!(item_rect(Row { index: usize::MAX, top: 0 }, size), None);
}

#[test]
fn the_picture_shows_the_visible_rows() {
    let mut list = filled(4);
    list.select(Some(3), 2);
    let scene = Scene { list: &list, height: 16, size: Size { width: 100, height: 32 }, marked: true };
    let found = strokes(&scene);
    let labels: Vec<_> = found.iter().filter_map(|stroke| match stroke {
        Stroke::Label { at, text, chosen } => Some((*at, text.to_vec(), *chosen)),
        Stroke::Back(_) | Stroke::Band(_) | Stroke::Mark(_) => None,
    }).collect();
    assert_eq!(labels, [((2, 0), b"c".to_vec(), false), ((2, 16), b"d".to_vec(), true)]);
    assert_eq!(found.iter().filter(|stroke| matches!(stroke, Stroke::Band(_))).count(), 1);
    assert!(matches!(found.last(), Some(Stroke::Mark(area)) if area.top == 16));
    let empty = ListBox::default();
    let scene = Scene { list: &empty, ..scene };
    assert!(matches!(strokes(&scene).last(), Some(Stroke::Mark(area)) if area.top == 0));
    assert_eq!(strokes(&Scene { marked: false, ..scene }).len(), 1);
}

#[test]
fn the_bar_sits_beside_the_client() {
    let client = relative_area(Rect { left: 12, top: 22, right: 247, bottom: 198 }, Point { x: 10, y: 20 });
    assert_eq!((client.left, client.top, client.right, client.bottom), (2, 2, 237, 178));
    let bar = bar_area(client);
    assert_eq!((bar.left, bar.top, bar.right, bar.bottom), (237, 2, 254, 178));
}

#[test]
fn only_the_bar_bit_changes() {
    assert_eq!((with_bar(0x5003_0001, true), with_bar(0x5023_0001, false)), (0x5023_0001, 0x5003_0001));
    assert!(has_bar(0x0020_0000) && !has_bar(0x0010_0000));
}

#[test]
fn a_point_gives_its_row() {
    assert_eq!((point_row(0x0028_0014), point_row(0xFFFF_0014)), (Some(40), None));
}

proptest! {
    #[test]
    fn the_caret_lights_only_where_it_is_seen(acts in proptest::collection::vec(proptest::option::of(proptest::bool::ANY), 0..12)) {
        let mut found = Standard::new(16, true);
        let mut lit = false;
        for act in acts {
            if let Some(seen) = act {
                found.light(seen);
                lit |= seen;
            } else {
                found.douse();
                lit = false;
            }
            prop_assert_eq!(found.caret(), lit);
        }
    }
}

proptest! {
    /// 動かすキーは矢印と改ページと端だけ。
    #[test]
    fn only_movement_keys_move(vk in any::<u32>()) {
        prop_assert_eq!(Key::from_vk(vk).is_some(), (0x21..=0x28).contains(&vk));
    }

    /// 棒は、出せて、項目が行に入らないときだけ。
    #[test]
    fn only_a_long_list_overflows(count in 0usize..30, rows in 0usize..30, scrolls in any::<bool>()) {
        let mut found = Standard::new(16, scrolls);
        found.list = filled(count);
        prop_assert_eq!(found.overflows(rows), scrolls && count > rows);
    }

    /// 絵は背景から始まり、文字は見える行の数まで、印は描くときだけ一つ。
    #[test]
    fn a_picture_holds_the_visible_rows(count in 0usize..30, chosen in proptest::option::of(0usize..30), height in 0u32..200, marked in any::<bool>()) {
        let mut list = filled(count);
        list.select(chosen, 4);
        let drawn = strokes(&Scene { list: &list, height: 16, size: Size { width: 100, height }, marked });
        prop_assert!(matches!(drawn.first(), Some(Stroke::Back(_))));
        let labels = drawn.iter().filter(|stroke| matches!(stroke, Stroke::Label { .. })).count();
        prop_assert!(labels <= usize::try_from(height >> 4).unwrap_or(0));
        prop_assert!(drawn.iter().filter(|stroke| matches!(stroke, Stroke::Mark(_))).count() <= usize::from(marked));
    }

    /// 棒はクライアントの右隣で同じ高さ。原点を引いた長方形は大きさが変わらない。
    #[test]
    fn a_bar_keeps_the_client_height(left in -100i32..100, top in -100i32..100, width in 0i32..300, height in 0i32..300, x in -100i32..100, y in -100i32..100) {
        let rect = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let client = relative_area(rect, Point { x, y });
        prop_assert_eq!((client.right.saturating_sub(client.left), client.bottom.saturating_sub(client.top)), (i64::from(width), i64::from(height)));
        let bar = bar_area(client);
        prop_assert_eq!((bar.left, bar.top, bar.bottom), (client.right, client.top, client.bottom));
    }

    /// 棒の様式の有無は、付けたり外したりした通り。
    #[test]
    fn a_bar_bit_reads_back(style in any::<u32>(), bar in any::<bool>()) {
        prop_assert_eq!(has_bar(with_bar(style, bar)), bar);
    }
}
