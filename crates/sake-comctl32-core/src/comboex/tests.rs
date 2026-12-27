use super::{Item, Items, edit_rect, height, style, unframed};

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
    assert_eq!((items.choose(2), items.current()), (None, 0));
    let taken = items.clear();
    assert_eq!((taken.len(), taken.first(), items.current()), (2, Some(&named), u32::MAX));
}

proptest::proptest! {
    /// Edit はコンボボックスの高さの中にあり、開くボタンの左で終わる。
    #[test]
    fn the_edit_stays_inside(width in 0i32..2000, version6 in proptest::bool::ANY, images in proptest::bool::ANY) {
        let rect = edit_rect(width, version6, images);
        proptest::prop_assert!(rect.top >= 0 && rect.bottom <= height(version6, images));
        proptest::prop_assert!(rect.right < width);
    }
}
