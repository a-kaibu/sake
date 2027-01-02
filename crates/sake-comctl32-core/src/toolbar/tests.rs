//! 帯の並びと大きさの性質。

use sake_winapi::word::Word;
use super::{ENABLED, Enabling, Rows, top, told, Button, Counted, Label, Toolbar, Request, Slot, Styles, added, button_at, button_bytes, divided, flat, framed, packed, read, read_wide, style, system_images, words};
use proptest::prelude::{ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, proptest};
use super::notify::{Notice, custom_draw, divider, reversed, shift, slot};
use sake_geom::{Rect, Size};

/// 区切りか、文字の有り無しのボタン。
fn buttons() -> impl Strategy<Value = Vec<Button>> {
    prop::collection::vec((any::<bool>(), prop::option::of((1i32..200, 1i32..40))), 0..8).prop_map(|list| {
        list.into_iter()
            .map(|(separator, text)| Button {
                bitmap: 0,
                command: 0,
                state: 4,
                style: u8::from(separator),
                data: 0,
                label: text.map(|(width, height)| Label { text: Vec::new(), size: Size { width, height } }),
            })
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn buttons_touch_and_end_at_the_maximum_width(buttons in buttons(), flat: bool, version6: bool) {
        let bar = Toolbar { buttons, version6, ..Toolbar::default() };
        let items = bar.items(flat);
        let size = bar.button_size();
        let mut left = 0;
        for rect in &items {
            prop_assert_eq!(rect.left, left);
            prop_assert_eq!(rect.bottom.checked_sub(rect.top), Some(size.height));
            left = rect.right;
        }
        prop_assert_eq!(bar.max_size(), Size { width: left, height: size.height });
    }

    #[test]
    fn a_bar_that_resizes_is_taller_than_its_buttons(buttons in buttons(), bits: u32) {
        let bar = Toolbar { buttons, ..Toolbar::default() };
        let height = bar.height(bits, Counted::Labels);
        prop_assert_eq!(height.is_none(), bits & 4 != 0);
        let extra: i32 = if divided(bits) { 6 } else { 4 };
        prop_assert!(height.is_none_or(|height| Some(height) == bar.button_size().height.checked_add(extra)));
        prop_assert!(bar.height(bits, Counted::Images).is_none_or(|bare| Some(bare) == extra.checked_add(22)));
    }

    #[test]
    fn a_size_packs_into_two_words(width: u16, height: u16, bits: u32) {
        let size = Size { width: i32::from(width), height: i32::from(height) };
        prop_assert_eq!(packed(size), u32::from(height) << 16 | u32::from(width));
        prop_assert_eq!(flat(bits), bits & 0x800 != 0);
    }

    #[test]
    fn a_button_is_read_from_its_words(words: [u32; 5], list: u32, top: u32, window: u32, own: u32, created: u32) {
        let found = read(&words);
        prop_assert_eq!((found.button.command, found.button.data, found.string), (words[1], u64::from(words[3]), u64::from(words[4])));
        prop_assert_eq!(u32::from(found.button.state), words[2] & 0xFF);
        prop_assert_eq!(button_at(Slot { list, index: 0 }, Word::Wide), list);
        prop_assert_eq!(button_at(Slot { list, index: 1 }, Word::Narrow), list.wrapping_add(button_bytes(Word::Narrow)));
        prop_assert_eq!((button_bytes(Word::Narrow), button_bytes(Word::Wide)), (20, 32));
        prop_assert_eq!(framed(Rect { left: 0, top, right: 1, bottom: 2 }).top, top.wrapping_add(2));
        prop_assert_eq!(added(Styles { window, own, created }), window | own & !(created | 0x1000_0000));
    }

    #[test]
    fn a_button_reads_back_as_written(raw: [u32; 5]) {
        let found = read(&raw);
        let [bitmap, command, flags, data, _] = raw;
        prop_assert_eq!(words(&found.button, Word::Narrow), Some(vec![bitmap, command, flags & 0xFFFF, data, 0]));
        let wide = words(&found.button, Word::Wide).unwrap_or_default();
        let mut again = [0; 8];
        again.copy_from_slice(&wide);
        prop_assert_eq!(read_wide(&again).button, found.button);
    }

    #[test]
    fn only_the_recorded_system_images_are_taken(instance: bool, bitmap in 0u32..8, size in 0u32..24, default_sizes: bool) {
        let request = Request { instance: if instance { u32::MAX } else { 0 }, bitmap, size, default_sizes };
        let taken = instance && (bitmap == 0 || bitmap == 4) && size == 20 && default_sizes;
        prop_assert_eq!(system_images(&request), taken.then_some(bitmap));
    }

    #[test]
    fn only_recorded_styles_are_taken(bits: u32) {
        let recorded = [0x5000_0B00, 0x5000_0944, 0x5000_0000].contains(&bits);
        let taken = style(bits);
        prop_assert_eq!(taken.is_some(), recorded);
        prop_assert!(taken.is_none_or(|own| own & bits == bits && own & 1 == 1));
    }
}

proptest! {
    /// 通知は元の値を順に持ち、項目の欄から後は 0。
    #[test]
    fn the_notice_holds_its_source(from in any::<u32>(), id in any::<u32>(), dc in any::<u32>(), width in 0i32..900, height in 0i32..900) {
        let bytes = custom_draw(Notice { from, id, dc, client: Size { width, height } });
        prop_assert_eq!(bytes.get(..4), Some(&from.to_le_bytes()[..]));
        prop_assert_eq!(bytes.get(16..20), Some(&dc.to_le_bytes()[..]));
        prop_assert!(bytes.iter().skip(36).all(|byte| *byte == 0));
    }

    /// ずれは下の語が横、上の語が縦。
    #[test]
    fn the_shift_reads_both_words(x in any::<i16>(), y in any::<i16>()) {
        let [a, b] = x.to_le_bytes();
        let [c, d] = y.to_le_bytes();
        prop_assert_eq!(shift(u32::from_le_bytes([a, b, c, d])), sake_geom::Point { x: i32::from(x), y: i32::from(y) });
    }
}

proptest! {
    /// 仕切り線は上から隣り合う二行。
    #[test]
    fn the_divider_is_two_rows(width in 0i32..900) {
        let [upper, lower] = divider(width);
        prop_assert_eq!(upper.bottom, lower.top);
        prop_assert_eq!((upper.right, lower.bottom), (width, 2));
    }
}

proptest! {
    /// CCS_BOTTOM の帯は親の下の端で終わり、他の帯は上の端から始まる。
    #[test]
    fn a_bottom_bar_ends_at_the_parent(parent in 0i32..900, tall in 0i32..100) {
        prop_assert_eq!(top(0x5000_0B03, Rows { parent, tall }).saturating_add(tall), parent);
        prop_assert_eq!(top(0x5000_0B00, Rows { parent, tall }), 0);
    }
}

proptest! {
    /// ずれて戻ると元の点。
    #[test]
    fn going_back_undoes_the_shift(x in any::<i32>(), y in any::<i32>()) {
        let back = reversed(sake_geom::Point { x, y });
        prop_assert_eq!((x.wrapping_add(back.x), y.wrapping_add(back.y)), (0, 0));
    }

    /// DC のハンドルの番地は四角の後。
    #[test]
    fn the_slot_follows_the_rectangle(block in 0u32..0x7FFF_0000) {
        prop_assert_eq!(slot(block), block.checked_add(16));
    }
}

proptest! {
    /// 覚える様式は、足した様式に作成の WS_VISIBLE を加えたもの。
    #[test]
    fn the_told_style_keeps_the_created_visibility(window in any::<u32>(), own in any::<u32>(), created in any::<u32>()) {
        let styles = Styles { window, own, created };
        prop_assert_eq!(told(styles) & 0x1000_0000, (window | created) & 0x1000_0000);
        prop_assert_eq!(told(styles) | 0x1000_0000, added(styles) | 0x1000_0000);
    }
}

proptest! {
    /// 有効の旗は、頼んだ番号の最初のボタンだけに替わる。
    #[test]
    fn enabling_only_touches_the_asked_button(command in 0u32..4, on in any::<bool>(), state in any::<u8>()) {
        let button = |command| Button { bitmap: 0, command, state, style: 0, data: 0, label: None };
        let mut bar = Toolbar { buttons: vec![button(1), button(2)], ..Toolbar::default() };
        let found = bar.enable(Enabling { command, on });
        prop_assert_eq!(found, command == 1 || command == 2);
        prop_assert_eq!(bar.state_of(command).map(|state| state & ENABLED != 0), found.then_some(on));
        let other = if command == 1 { 2 } else { 1 };
        prop_assert_eq!(bar.state_of(other), Some(state));
    }
}
