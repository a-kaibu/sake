//! コンボボックスの一覧の試験。

use super::List;
use crate::win::cases::User32Case;

#[test]
fn a_sorted_list_inserts_in_order() {
    let order = |first: &[u8], second: &[u8]| Some(first.cmp(second));
    let mut list = List::new(true);
    assert_eq!(list.add(b"640x480".to_vec(), order), Ok(0));
    assert_eq!(list.add(b"800x600".to_vec(), order), Ok(1));
    assert_eq!(list.add(b"1024x768".to_vec(), order), Ok(0));
    assert_eq!(list.item(0), Some(b"1024x768".as_slice()));
    assert_eq!((list.item(3), list.item(u32::MAX)), (None, None));
    assert!(list.select(1));
    assert_eq!(list.add(b"0".to_vec(), order), Err(User32Case::ComboInsertBeforeSelection));
    assert_eq!(list.add(b"9".to_vec(), order), Ok(3));
    assert_eq!((list.count(), list.selected()), (Some(4), Some(1)));
    assert_eq!((list.select(9), list.selected()), (false, Some(1)));
    assert_eq!((list.select(u32::MAX), list.selected()), (false, None));
    assert_eq!(list.add(b"1".to_vec(), |_, _| None), Err(User32Case::ComboUnsortedText));
    assert_eq!(list.add(b"X".to_vec(), |_, _| Some(core::cmp::Ordering::Equal)), Err(User32Case::ComboUnsortedText));
    assert_eq!(list.count(), Some(4));
}
