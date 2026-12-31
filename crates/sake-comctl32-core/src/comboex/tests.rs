use super::{Asked, Change, Command, Edited, IMAGE_CALLBACK, Item, Items, Look, Numbers, asked_of_parent, changed, edit_change, edit_rect, height, insertable, item_height, style, unframed, written};

#[test]
fn only_the_measured_style() {
    assert_eq!(style(0x5080_0042), Some(0x5000_0042));
    assert_eq!(style(0x5000_0042), None);
    assert_eq!(unframed(0x5080_0000), 0x5000_0000);
}

#[test]
fn items_are_appended_and_chosen() {
    let mut items = Items::default();
    assert_eq!(items.current(), u32::MAX);
    let named = Item { text: vec![65], ..Item::default() };
    assert_eq!(items.append(u32::MAX, named.clone()), Some(0));
    assert_eq!(items.append(1, Item::default()), Some(1));
    assert_eq!(items.append(0, Item::default()), None);
    assert_eq!(items.choose(0), Some([65].as_slice()));
    assert_eq!(items.choose(2), None);
    assert_eq!(items.current(), 0);
    let taken = items.clear();
    assert_eq!((taken.len(), taken.first(), items.current()), (2, Some(&named), u32::MAX));
}

#[test]
fn the_fields_follow_the_mask() {
    assert!(insertable(0x17) && insertable(0x37));
    assert!(!insertable(0x07) && !insertable(0x3F));
    let item = Item { text: Vec::new(), image: 1, selected_image: 2, indent: 3, lparam: 4 };
    assert_eq!(written(Asked { at: 0x100, mask: 0x37 }, &item), Some((vec![(0x110, 1), (0x114, 2), (0x11C, 3), (0x120, 4)], true)));
    assert_eq!(written(Asked { at: 0, mask: 2 }, &item), Some((vec![(16, 1)], false)));
    assert_eq!(written(Asked { at: 0, mask: 8 }, &item), None);
    assert_eq!(edit_change(Command { wparam: 0x0005_0007, id: 8 }), Some(0x0005_0008));
    assert_eq!(edit_change(Command { wparam: 0x0003_0007, id: 8 }), None);
}

proptest::proptest! {
    /// Edit はコンボボックスの高さの中にあり、開くボタンの左で終わる。
    #[test]
    fn the_edit_stays_inside(width in 0i32..2000, version6 in proptest::bool::ANY, images in proptest::bool::ANY) {
        let look = Look { version6, images };
        let rect = edit_rect(width, look);
        proptest::prop_assert!(rect.top >= 0 && rect.bottom <= height(look));
        proptest::prop_assert!(rect.right < width);
        proptest::prop_assert!(item_height(look) < height(look));
    }

    /// WS_BORDER を外すと、他の様式は変わらない。
    #[test]
    fn unframing_keeps_the_other_styles(window in proptest::num::u32::ANY) {
        proptest::prop_assert_eq!(unframed(window) | 0x0080_0000, window | 0x0080_0000);
        proptest::prop_assert_eq!(unframed(window) & 0x0080_0000, 0);
    }

    /// 足した項目の番号は足す前の数で、選べばその番号になる。
    #[test]
    fn an_appended_item_can_be_chosen(before in 0usize..8) {
        let mut items = Items { items: vec![Item::default(); before], selected: None };
        let number = items.append(u32::MAX, Item::default()).unwrap();
        proptest::prop_assert_eq!(usize::try_from(number).unwrap(), before);
        proptest::prop_assert!(items.choose(number).is_some());
        proptest::prop_assert_eq!(items.current(), number);
    }

    /// 欄の旗は、記録した組の中の欄だけを読み書きする。
    #[test]
    fn only_measured_fields_are_taken(mask in 0u32..0x80, at in proptest::num::u32::ANY) {
        proptest::prop_assert_eq!(insertable(mask), mask == 0x17 || mask == 0x37);
        let found = written(Asked { at, mask }, &Item::default());
        proptest::prop_assert_eq!(found.is_some(), mask & 0x48 == 0);
        if let Some((fields, texted)) = found {
            proptest::prop_assert_eq!(fields.len(), usize::try_from((mask & 0x36).count_ones()).unwrap());
            proptest::prop_assert_eq!(texted, mask & 1 != 0);
        }
    }

    /// CBN_EDITCHANGE だけを、番号を付け替えて親へ送る。
    #[test]
    fn only_edit_changes_are_passed_on(code in 0u32..16, from in 0u32..0x1_0000, id in 0u32..0x1_0000) {
        let told = edit_change(Command { wparam: code << 16 | from, id });
        proptest::prop_assert_eq!(told, (code == 5).then_some(5u32 << 16 | id));
    }

    /// 置いた文字があれば書き直し、渡していない画像は尋ねる値に戻る。
    #[test]
    fn a_stored_text_is_written_back(stored in proptest::bool::ANY, image in proptest::option::of(0i32..8), lparam in proptest::option::of(0u32..8)) {
        let mut edited = Edited { text: stored.then(|| vec![65]), image: 3, selected_image: 4, indent: 5, lparam: 6 };
        let written = edited.change(Change { image, lparam, ..Change::default() }).map(<[u16]>::to_vec);
        proptest::prop_assert_eq!(written, stored.then(|| vec![65]));
        let kept = if stored { IMAGE_CALLBACK } else { 3 };
        proptest::prop_assert_eq!(edited.image, image.unwrap_or(kept));
        proptest::prop_assert_eq!(edited.lparam, lparam.unwrap_or(6));
        proptest::prop_assert_eq!(edited.indent, 5);
    }

    /// CBEM_SETITEMW の欄は、旗のあるものだけ。
    #[test]
    fn the_changed_fields_follow_the_mask(mask in 0u32..0x80, words in proptest::array::uniform4(proptest::num::u32::ANY)) {
        let [image, selected, indent, lparam] = words;
        let found = changed(mask, Numbers { image, selected, indent, lparam });
        proptest::prop_assert_eq!(found.is_some(), mask & 0x48 == 0);
        if let Some(change) = found {
            proptest::prop_assert_eq!(change.image.is_some(), mask & 2 != 0);
            proptest::prop_assert_eq!(change.lparam, (mask & 0x20 != 0).then_some(words[3]));
        }
    }

    /// 値のある画像は親に尋ねない。
    #[test]
    fn only_missing_images_are_asked_for(mask in 0u32..0x40, image in -1i32..3, selected in -1i32..3) {
        let asked = asked_of_parent(mask, [image, selected]);
        proptest::prop_assert_eq!(asked & !(mask & 6), 0);
        proptest::prop_assert_eq!(asked & 2 != 0, image == -1 && mask & 2 != 0);
    }

    /// 項目には渡した欄だけが入る。
    #[test]
    fn only_given_fields_change(indent in proptest::option::of(0i32..8)) {
        let mut item = Item { indent: 2, lparam: 9, ..Item::default() };
        item.apply(Change { indent, ..Change::default() });
        proptest::prop_assert_eq!(item, Item { indent: indent.unwrap_or(2), lparam: 9, ..Item::default() });
    }
}
