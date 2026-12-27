use super::{Item, Items, Look, edit_change, edit_rect, height, insertable, item_height, style, unframed, written};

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
    assert_eq!(written(0x37, &item), Some((vec![(16, 1), (20, 2), (28, 3), (32, 4)], true)));
    assert_eq!(written(0x02, &item), Some((vec![(16, 1)], false)));
    assert_eq!(written(0x08, &item), None);
    assert_eq!(edit_change(0x0005_0007, 8), Some(0x0005_0008));
    assert_eq!(edit_change(0x0003_0007, 8), None);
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
}
