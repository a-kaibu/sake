//! 雛形を読んでメニューを作る関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::{LoadMenu, Loading, MenuResource, PAGE, load_menu_indirect, readable};
use crate::menu::Menus;
use crate::testing::guest_of;

const NAME: u16 = 7;
/// 名前の文字列を置く番地 (番号と読まれない 64 KB の上)。
const NAMED: u32 = 0x3_0000;

proptest! {
    /// 読めるページの終わりで雛形の読みを止める。
    #[test]
    fn a_template_is_read_up_to_the_first_unreadable_page(start in 0_u32..PAGE, pages in 1_u32..3) {
        let end = PAGE.wrapping_mul(pages.wrapping_add(1));
        let from = PAGE.wrapping_add(start);
        let mut memory: BTreeMap<u32, u8> = (from..end.wrapping_add(PAGE)).filter(|at| *at < end).map(|at| (at, 0)).collect();
        let read = readable(&mut guest_of(&mut memory), from);
        prop_assert_eq!(read.ok().map(|bytes| bytes.len()), usize::try_from(end.saturating_sub(from)).ok());
    }

    /// 資源の番号の名前は尋ね、無ければ NULL と ERROR_RESOURCE_NAME_NOT_FOUND。在れば版 0 の雛形の新しいメニュー。
    #[test]
    fn a_menu_resource_is_asked_for_and_built(id in any::<u16>()) {
        let mut memory = BTreeMap::new();
        let mut menus = Menus::default();
        let args = (Hinstance(0), Va::new(u32::from(NAME)));
        let view = Loading { menus: &mut menus, guest: guest_of(&mut memory) };
        let asked = LoadMenu::<false>::start(view, args);
        let named = matches!(asked, Ok(Step::Ask(MenuResource { module: 0, key: sake_pe::Key::Id(NAME) }, ())));
        prop_assert!(named);
        let view = Loading { menus: &mut menus, guest: guest_of(&mut memory) };
        let missing = LoadMenu::<false>::resume(view, (), None);
        let missed = matches!(missing, Ok(Step::Done(answer)) if answer.value == 0 && answer.error == Some(WinError::RESOURCE_NAME_NOT_FOUND));
        prop_assert!(missed);
        let bytes: Vec<u8> = [0_u16, 0, 0x80, id, 0].iter().flat_map(|word| word.to_le_bytes()).collect();
        let view = Loading { menus: &mut menus, guest: guest_of(&mut memory) };
        let Ok(Step::Done(answer)) = LoadMenu::<false>::resume(view, (), Some((0, bytes))) else { return Err(TestCaseError::fail("作らない")) };
        prop_assert_eq!(menus.item(answer.value, 0).map(|item| item.id), Some(u32::from(id)));
    }
}

/// "#" と十進の数の名前は、W 版では番号、A 版では扱わない。
#[test]
fn only_the_wide_version_reads_a_hashed_name_as_a_number() {
    let mut memory: BTreeMap<u32, u8> = (NAMED..).zip(b"#\x007\x00\x00\x00".iter().copied()).collect();
    let mut menus = Menus::default();
    let args = (Hinstance(0), Va::new(NAMED));
    let wide = LoadMenu::<true>::start(Loading { menus: &mut menus, guest: guest_of(&mut memory) }, args);
    assert!(matches!(wide, Ok(Step::Ask(MenuResource { key: sake_pe::Key::Id(NAME), .. }, ()))));
    let mut memory: BTreeMap<u32, u8> = (NAMED..).zip(b"#7\x00".iter().copied()).collect();
    assert!(LoadMenu::<false>::start(Loading { menus: &mut menus, guest: guest_of(&mut memory) }, args).is_err());
}

/// 知らない版のメモリの雛形は NULL で、最後のエラーを変えない。
#[test]
fn an_unknown_version_in_memory_makes_no_menu() {
    let mut memory: BTreeMap<u32, u8> = (PAGE..PAGE.wrapping_mul(2)).map(|at| (at, 0xAA)).collect();
    let mut menus = Menus::default();
    let answer = load_menu_indirect(Loading { menus: &mut menus, guest: guest_of(&mut memory) }, (Va::new(PAGE),));
    assert!(matches!(answer, Ok(answer) if answer.value == 0 && answer.error.is_none()));
}
