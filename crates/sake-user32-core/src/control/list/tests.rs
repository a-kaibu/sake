//! コンボボックスの一覧の試験。

use proptest::prelude::*;

use super::List;
use crate::cases::User32Case;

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

proptest! {
    /// 並べる一覧は入れた順によらず並びの順になり (同じ文字は入れた順)、選んだ項目より前へは入れられない。
    #[test]
    fn a_sorted_list_inserts_like_a_stable_sort(texts in prop::collection::vec("[a-c]{0,2}", 0..8), chosen in 0u32..8) {
        let mut list = List::new(true);
        prop_assert!(list.sorted());
        for text in &texts {
            let added = list.add(text.clone().into_bytes(), |first, second| Some(first.cmp(second)));
            prop_assert!(added.is_ok());
        }
        let mut sorted: Vec<Vec<u8>> = texts.iter().map(|text| text.clone().into_bytes()).collect();
        sorted.sort();
        let listed: Vec<Vec<u8>> = list.choices().map(|(text, _)| text.to_vec()).collect();
        prop_assert_eq!(&listed, &sorted);
        let selected = list.select(chosen);
        let mut want = sorted.get(sake_num::host_len(chosen)).cloned().filter(|_| selected).unwrap_or_default();
        want.push(0);
        prop_assert_eq!(list.chosen_text(), want);
        prop_assert_eq!(list.choices().filter(|(_, marked)| *marked).count(), usize::from(selected));
    }
}
