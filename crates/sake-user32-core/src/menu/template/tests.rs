use proptest::prelude::*;

use super::build;
use crate::cases::User32Case;
use crate::menu::Menus;

/// 古い形と拡張の形の雛形を、どのバイトで切っても、壊れた雛形として断る (終わりの後を読まない)。切らなければメニューになる。
#[test]
fn a_cut_template_is_refused() {
    let old: [u16; 12] = [0, 0, 0, 5, 0x61, 0, 0x90, 0x62, 0, 0x80, 6, 0];
    let extended: [u16; 26] = [1, 4, 0, 0, 0, 0, 0, 0, 7, 0, 0x81, 0x61, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0x80, 0, 0, 0];
    for (words, used) in [(&old[..], 24usize), (&extended[..], 48)] {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        for cut in 0..used {
            let got = build(&mut Menus::default(), 0, bytes.get(..cut).unwrap_or_default());
            assert_eq!(got, Err(User32Case::BrokenMenuResource), "{cut}");
        }
        assert!(matches!(build(&mut Menus::default(), 0, &bytes), Ok(Some(_))));
    }
}

/// 一つの段の項目の番号と名前から、古い形の雛形を作る。
fn old_template(items: &[(u16, Vec<u16>)]) -> Vec<u8> {
    let mut words = vec![0u16, 0];
    for (at, (id, name)) in items.iter().enumerate() {
        words.push(if at.wrapping_add(1) == items.len() { 0x80 } else { 0 });
        words.push(*id);
        words.extend(name);
        words.push(0);
    }
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

proptest! {
    /// 古い形の一つの段は、書いた順の番号と名前の項目のメニューになる。空の名前は名前の無い項目。
    #[test]
    fn an_old_template_makes_its_items_in_order(items in proptest::collection::vec((any::<u16>(), proptest::collection::vec(1u16.., 0..6)), 1..6)) {
        let mut menus = Menus::default();
        let handle = build(&mut menus, 0, &old_template(&items)).ok().flatten();
        let made = handle.and_then(|handle| menus.get(handle));
        prop_assert!(made.is_some());
        let got: Vec<(u32, Option<Vec<u16>>)> = made.into_iter().flat_map(|menu| &menu.items).map(|item| (item.id, item.text.clone())).collect();
        let written: Vec<(u32, Option<Vec<u16>>)> = items.iter().map(|(id, name)| (u32::from(*id), Some(name.clone()).filter(|name| !name.is_empty()))).collect();
        prop_assert_eq!(got, written);
    }

    /// どんなバイトでも、読み終えるか断る。
    #[test]
    fn any_bytes_are_read_or_refused(base in any::<u32>(), bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let mut menus = Menus::default();
        if let Ok(Some(handle)) = build(&mut menus, base, &bytes) {
            prop_assert!(menus.get(handle).is_some());
        }
    }
}
