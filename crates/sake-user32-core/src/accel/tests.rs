//! 表の覚え、行の読み書き、合い方、メニューの段の性質。

use sake_winapi::encoding::Encoding;
use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap as Model;
use sake_kernel32_core::codepage::CodePage;
use sake_pe::Key;
use sake_winapi::args::{DataLength, Haccel, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::{FALSE, TRUE};

use super::calls::{Accelerating, copy_accelerator_table_w, create_accelerator_table_a, create_accelerator_table_w, destroy_accelerator_table};
use super::keys::{Input, first_match, japanese_units, matches, typed, typed_bytes};
use super::route::{Act, Route, Stage, Target, available, place, searches_system_menu, stage};
use super::rows::{ACCEL_ROW, KeyText, ansi_key, ansi_unit, parse, read_row, row_count, written_row};
use super::{Accels, Dropped, Row};
use crate::menu::{Item, Menu, Menus};

fn any_row() -> impl Strategy<Value = Row> {
    (any::<u8>(), prop_oneof![0u16..4, any::<u16>()], any::<u16>()).prop_map(|(flags, key, cmd)| Row { flags, key, cmd })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_resource_reads_back_the_rows_it_was_built_from(rows in prop::collection::vec(any_row(), 1..6), cut in 0usize..8) {
        let rows: Vec<Row> = rows.into_iter().map(|row| Row { flags: row.flags & 0x7F, ..row }).collect();
        let last = rows.len().saturating_sub(1);
        let mut bytes = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let flags = if index == last { u16::from(row.flags) | 0x80 } else { u16::from(row.flags) };
            for word in [flags, row.key, row.cmd, 0] {
                bytes.extend(word.to_le_bytes());
            }
        }
        prop_assert_eq!(parse(&bytes), Ok(rows));
        let short = bytes.get(..bytes.len().saturating_sub(cut.saturating_add(1))).map(parse);
        let refused = matches!(short, Some(Err(_)));
        prop_assert!(refused);
    }

    #[test]
    fn only_one_to_32767_rows_make_a_table(count in prop_oneof![0u32..3, 0x7FFDu32..0x8003, any::<u32>()]) {
        prop_assert_eq!(row_count(count).is_some(), count > 0 && count < 0x8000);
    }

    #[test]
    fn virtual_rows_keep_their_keys_in_every_encoding(bytes in any::<[u8; ACCEL_ROW]>(), japanese in any::<bool>(), encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let pages = if japanese { CodePage::Japanese } else { CodePage::Western };
        let text = if encoding == Encoding::Wide { KeyText::Wide } else { KeyText::Ansi(pages) };
        let row = read_row(text, bytes);
        let written = written_row(text, row);
        prop_assert_eq!(row.flags, bytes[0] & 0x7F);
        if bytes[0] & 1 != 0 || encoding == Encoding::Wide {
            prop_assert_eq!(written, [row.flags, 0, bytes[2], bytes[3], bytes[4], bytes[5]]);
        }
    }

    #[test]
    fn ascii_keys_survive_the_ansi_round_trip(byte in 0x20u8..0x7F, japanese in any::<bool>()) {
        let pages = if japanese { CodePage::Japanese } else { CodePage::Western };
        prop_assert_eq!(ansi_unit(pages, byte), u16::from(byte));
        prop_assert_eq!(ansi_key(sake_kernel32_core::codepage::cp932::Encoded::One(byte), 0), u16::from(byte));
    }

    #[test]
    fn the_first_matching_row_in_table_order_wins(rows in prop::collection::vec(any_row(), 0..6), value in prop_oneof![0u32..4, any::<u32>()], held in any::<u8>(), character in any::<bool>()) {
        let input = if character { Input::Char(value) } else { Input::Virtual(value) };
        let expected = rows.iter().find(|&&row| matches(row, input, held)).map(|row| row.cmd);
        prop_assert_eq!(first_match(&rows, input, held), expected);
    }

    #[test]
    fn typed_characters_are_the_units_of_the_bytes(wparam in any::<u32>(), system in any::<bool>()) {
        let Some(bytes) = typed_bytes(CodePage::Japanese, wparam, system) else {
            prop_assert!(!system && wparam >= 1 << 31);
            return Ok(());
        };
        let [first, second] = japanese_units(bytes);
        prop_assert_eq!(typed(CodePage::Japanese, bytes), u32::from(second) << 16 | u32::from(first));
    }

    #[test]
    fn system_menus_are_searched_when_made_or_offered(made in any::<bool>(), style in any::<u32>(), cmd in prop_oneof![0xF000u16..0xF200, any::<u16>()]) {
        let searched = searches_system_menu(made, style, cmd);
        prop_assert!(!made || searched);
        prop_assert!(made || style & 0x0008_0000 != 0 || !searched);
    }
}

#[test]
fn made_tables_are_new_handles_and_one_drop_removes_them() {
    let mut accels = Accels::default();
    let first = accels.insert_made(vec![Row { flags: 1, key: 2, cmd: 3 }]);
    let second = accels.insert_made(Vec::new());
    assert_ne!(first, second);
    let Some(first) = first else { panic!("no handle") };
    assert_eq!(accels.rows(first).map(<[Row]>::len), Some(1));
    assert_eq!(accels.drop_once(first), Dropped::Gone);
    assert_eq!(accels.rows(first), None);
    assert_eq!(accels.drop_once(first), Dropped::Missing);
}

#[test]
fn a_resource_table_lives_until_every_load_is_dropped() {
    let mut accels = Accels::default();
    let name = (7, Key::Id(1));
    assert_eq!(accels.reload(&name), None);
    let Some(handle) = accels.insert_loaded(name.clone(), Vec::new()) else { panic!("no handle") };
    assert_eq!(accels.reload(&name), Some(handle));
    assert_eq!(accels.drop_once(handle), Dropped::Shared);
    assert_eq!(accels.drop_once(handle), Dropped::Gone);
    assert_eq!(accels.reload(&name), None);
}

/// 行に [ポップアップ [番号 5]] を持つメニュー。
fn nested() -> Option<(Menus, u32, u32)> {
    let mut menus = Menus::default();
    let sub = menus.insert(Menu { items: vec![Item { id: 5, ..Item::default() }], ..Menu::default() })?.get();
    let bar = menus.insert(Menu { items: vec![Item { sub: Some(sub), ..Item::default() }], ..Menu::default() })?.get();
    Some((menus, bar, sub))
}

#[test]
fn the_place_is_the_top_level_row_that_holds_the_command() {
    let Some((menus, bar, sub)) = nested() else { panic!("no menus") };
    assert_eq!(place(&menus, bar, 5), Ok(Some(0)));
    assert_eq!(place(&menus, sub, 5), Ok(Some(0)));
    assert_eq!(place(&menus, bar, 6), Ok(None));
}

#[test]
fn the_stages_open_choose_and_close_the_popup() {
    let Some((menus, bar, sub)) = nested() else { panic!("no menus") };
    let route = Route { hwnd: Hwnd(1), cmd: 5, menu: bar, system: false, position: 0 };
    let free = Target { style: 0, captured: false };
    let opened = stage(&menus, route, Stage::Open, free);
    assert_eq!(opened, Ok(vec![Act::Send { message: 0x117, wparam: sub, lparam: 0 }, Act::Then(Stage::Choose(Some(sub)))]));
    let chosen = stage(&menus, route, Stage::Choose(Some(sub)), free);
    assert_eq!(chosen, Ok(vec![Act::Send { message: 0x111, wparam: 0x0001_0005, lparam: 0 }, Act::Then(Stage::Close(sub))]));
    let closed = stage(&menus, route, Stage::Close(sub), free);
    assert_eq!(closed, Ok(vec![Act::Send { message: 0x125, wparam: sub, lparam: 0 }]));
    assert!(!available(&menus, route, Target { captured: true, ..free }));
    assert!(!available(&menus, route, Target { style: 0x0800_0000, ..free }));
}

/// 番地 `IN` に `bytes`、番地 `OUT` に同じ長さの書ける場所を持つメモリ。
fn memory(bytes: &[u8]) -> sake_ordered::BTreeMap<u32, u8> {
    let mut memory = sake_ordered::BTreeMap::new();
    for ((&byte, from), to) in bytes.iter().zip(IN..).zip(OUT..) {
        memory.insert(from, byte);
        memory.insert(to, 0);
    }
    memory
}

const IN: u32 = 0x1000;
const OUT: u32 = 0x9000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_made_table_copies_back_its_virtual_rows_and_goes_with_one_destroy(rows in prop::collection::vec(any_row(), 1..5), ansi in any::<bool>(), process in any::<u32>()) {
        let rows: Vec<Row> = rows.into_iter().map(|row| Row { flags: (row.flags & 0x7F) | 1, ..row }).collect();
        let bytes: Vec<u8> = rows.iter().flat_map(|&row| written_row(KeyText::Wide, row)).collect();
        let mut memory = memory(&bytes);
        let mut accels = Accels::default();
        let count = DataLength(u32::try_from(rows.len())?);
        macro_rules! state {
            () => {
                Accelerating { accels: &mut accels, guest: Guest::new(&mut memory, ProcessId::saved(process, NonZeroU32::MIN, InstanceId::new(1))), pages: CodePage::Western }
            };
        }
        let made = if ansi { create_accelerator_table_a(state!(), (Va::new(IN), count)) } else { create_accelerator_table_w(state!(), (Va::new(IN), count)) };
        let Ok(made) = made else { return Err(TestCaseError::fail("not made")) };
        let table = Haccel(made.value);
        let Ok(copied) = copy_accelerator_table_w(state!(), (table, Va::new(OUT), count)) else { return Err(TestCaseError::fail("not copied")) };
        prop_assert_eq!(copied.value, count.0);
        for ((index, &byte), to) in bytes.iter().enumerate().zip(OUT..) {
            prop_assert_eq!(memory.get(&to).copied(), Some(byte), "byte {}", index);
        }
        let destroyed = destroy_accelerator_table(state!(), (table,)).map(|answer| answer.value);
        prop_assert_eq!(destroyed.ok(), Some(TRUE));
        let again = destroy_accelerator_table(state!(), (table,)).map(|answer| answer.value);
        prop_assert_eq!(again.ok(), Some(FALSE));
    }

    #[test]
    fn loads_and_drops_count_like_a_reference_count(steps in prop::collection::vec((0u32..3, any::<bool>()), 0..40)) {
        let mut accels = Accels::default();
        let mut model: Model<u32, (u32, u32)> = Model::new();
        for (name, load) in steps {
            let key = (name, Key::Id(1));
            if load {
                let handle = match accels.reload(&key) {
                    Some(handle) => handle,
                    None => accels.insert_loaded(key, Vec::new()).ok_or_else(|| TestCaseError::fail("handles"))?,
                };
                let entry = model.entry(name).or_insert((handle, 0));
                prop_assert_eq!(entry.0, handle);
                entry.1 = entry.1.saturating_add(1);
            } else if let Some(&(handle, loads)) = model.get(&name) {
                let left = loads.saturating_sub(1);
                let dropped = accels.drop_once(handle);
                if left == 0 {
                    model.remove(&name);
                    prop_assert_eq!(dropped, Dropped::Gone);
                } else {
                    model.insert(name, (handle, left));
                    prop_assert_eq!(dropped, Dropped::Shared);
                }
            }
        }
    }

    #[test]
    fn a_command_is_only_sent_when_the_window_can_take_it(style in any::<u32>(), captured in any::<bool>(), system in any::<bool>()) {
        let Some((menus, bar, sub)) = nested() else { return Err(TestCaseError::fail("no menus")) };
        let route = Route { hwnd: Hwnd(1), cmd: 5, menu: bar, system, position: 0 };
        let target = Target { style, captured };
        let Ok(acts) = stage(&menus, route, Stage::Choose(Some(sub)), target) else { return Err(TestCaseError::fail("lost")) };
        let sent = acts.iter().filter(|act| matches!(act, Act::Send { .. })).count();
        prop_assert_eq!(sent, usize::from(available(&menus, route, target)));
        prop_assert_eq!(acts.last(), Some(&Act::Then(Stage::Close(sub))));
    }
}
