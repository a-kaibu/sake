use proptest::prelude::*;
use crate::insets::placed;
use sake_geom::{Point, Rect, Size};

use super::{Framed, mnemonic, on_screen, press_point, request, select_state};
use crate::popup::{Across, Down, Layout};

fn any_point() -> impl Strategy<Value = Point<i32>> {
    (-5000i32..5000, -5000i32..5000).prop_map(|(x, y)| Point { x, y })
}

fn any_row() -> impl Strategy<Value = Rect<i32>> {
    (0i32..500, 0i32..500, 1i32..300, 1i32..40).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

proptest! {
    /// 追跡が読む状態は灰色・無効・印だけである。
    #[test]
    fn only_the_read_states_remain(state in any::<u32>()) {
        for bit in 0..32u32 {
            let flag = 1u32.checked_shl(bit).unwrap();
            prop_assert_eq!(select_state(state) & flag != 0, state & flag != 0 && [1, 2, 8].contains(&flag));
        }
    }

    /// 扱う旗は旗ごとの意味になり、他の旗が一つでもあれば拒む。
    #[test]
    fn a_request_follows_its_flags(flags in any::<u32>(), at in any_point()) {
        match request(flags, at) {
            Some(found) => {
                prop_assert_eq!(flags & !0x01AA, 0);
                prop_assert_eq!(found.anchor.at, at);
                prop_assert_eq!(found.anchor.across == Across::Right, flags & 0x0008 != 0);
                prop_assert_eq!(found.anchor.down == Down::Bottom, flags & 0x0020 != 0);
                prop_assert_eq!(found.notify, flags & 0x0080 == 0);
                prop_assert_eq!(found.returning, flags & 0x0100 != 0);
            }
            None => prop_assert!(flags & !0x01AA != 0),
        }
    }

    /// 画面の中 (座標が負でない) のウィンドウでは、押す点は画面の上の項目の中にあり、ウィンドウの長方形から作った並びは元の大きさと項目を持つ。
    #[test]
    fn the_press_point_is_inside_the_item(origin in (0i32..5000, 0i32..5000).prop_map(|(x, y)| Point { x, y }), row in any_row(), width in 0i32..800, height in 0i32..800) {
        let item = on_screen(origin, row);
        prop_assert!(item.contains(press_point(origin, row)));
        prop_assert_eq!(Point { x: item.left.saturating_sub(origin.x), y: item.top.saturating_sub(origin.y) }, Point { x: row.left, y: row.top });
        let size = Size { width, height };
        let layout = Layout::of(placed(origin, size), vec![row]);
        prop_assert_eq!(layout.size, size);
        prop_assert_eq!(layout.rows, vec![row]);
    }

    /// 下線の文字は、初めの一つだけの `&` の次の文字の大文字である。`&&` は印でない。
    #[test]
    fn the_mnemonic_follows_a_single_ampersand(before in "[a-z ]{0,5}", letter in "[a-z]", after in "[a-z&]{0,5}") {
        let units: Vec<u16> = format!("{before}&&{before}&{letter}{after}").encode_utf16().collect();
        let expected: Vec<u16> = letter.to_ascii_uppercase().encode_utf16().collect();
        prop_assert_eq!(mnemonic(&units), expected.first().copied());
        let plain: Vec<u16> = format!("{before}&&{before}").encode_utf16().collect();
        prop_assert_eq!(mnemonic(&plain), None);
    }

    /// メニューの行は枠の内側で、下の端はクライアントの上の端である。
    #[test]
    fn the_menu_row_lies_between_the_caption_and_the_client(origin in (0i32..5000, 0i32..5000).prop_map(|(x, y)| Point { x, y }), width in 40i32..800, border in 0i32..10, top in 10i32..60, bar in 1i32..60) {
        let frame = placed(origin, Size { width, height: 400 });
        let client = Rect { top: frame.top.saturating_add(top).saturating_add(bar), ..frame };
        let row = Framed { frame, client, border, top }.menu_row();
        prop_assert_eq!(row.bottom, client.top);
        prop_assert_eq!(row.bottom.saturating_sub(row.top), bar);
        prop_assert_eq!((row.left.saturating_sub(frame.left), frame.right.saturating_sub(row.right)), (border, border));
    }
}
