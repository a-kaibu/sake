//! メニューの表と項目の性質。

use core::num::NonZeroU32;

use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::item::{Fields, Item, ItemState, Kind, Label, MFS_DEFAULT, MFT_SEPARATOR, Marks};
use super::radio::Range;
use super::system::{insert_system_menu, system_item};
use super::whole::{Chosen, Gmdi, Mim, Whole};
use super::{Bar, CommandId, Menu, Menus, Target};
use crate::cases::User32Case;

/// 番号 `id` の、名前の無い項目。
fn plain(id: u32) -> Item {
    Item { id, ..Item::default() }
}

/// 番号 `id` の、サブメニュー `sub` の項目。
fn popup(id: u32, sub: u32) -> Item {
    Item { sub: Some(sub), ..plain(id) }
}

/// GetMenuItemRect が忘れた行を並べ直す旗は、全ての項目を計り、並べ、活性の色の行の 0x800 だけ (Windows 実機
/// guest/killmenu.golden)。測っていない行 (計っていない項目がある、並べていない、非活性の色) は並べ直さずに拒む。
#[test]
fn only_a_measured_active_laid_out_bar_is_relaid() {
    let item = |measured| Item { measured, ..plain(1) };
    for laid_out in [false, true] {
        for inactive in [false, true] {
            for measured in [[false, false], [true, false], [false, true], [true, true]] {
                let menu = Menu { items: measured.iter().map(|&m| item(m)).collect(), bar: Bar { laid_out, inactive }, ..Menu::default() };
                let want = (laid_out && !inactive && measured == [true, true]).then_some(0x800);
                assert_eq!(menu.relaid_flags(), want, "laid_out={laid_out} inactive={inactive} measured={measured:?}");
            }
        }
    }
}

/// メニューは自分と、入れ子の下のメニューまでに着き、上のメニューには着かない (SetMenuItemInfoA が輪を作るつなぎを拒む根拠)。
#[test]
fn a_menu_reaches_itself_and_its_submenus() {
    let mut menus = Menus::default();
    let holder = |sub| Menu { items: vec![popup(sub, sub)], ..Menu::default() };
    let handles = [Some(Menu::default()), None, None].into_iter().fold(Vec::new(), |mut made: Vec<u32>, menu: Option<Menu>| {
        let menu = menu.unwrap_or_else(|| holder(made.last().copied().unwrap_or(0)));
        made.extend(menus.insert(menu).map(NonZeroU32::get));
        made
    });
    let [low, middle, top] = handles[..] else { panic!("{handles:?}") };
    for (from, reached) in [(low, [true, false, false]), (middle, [true, true, false]), (top, [true, true, true])] {
        assert_eq!([low, middle, top].map(|to| menus.reaches(from, Target(to))), reached, "{from:#x}");
    }
}

/// ウィンドウを壊すと、そのシステムメニューとそれを持つメニューだけが無くなり、他のウィンドウのものは残る。
#[test]
fn a_window_takes_its_system_menu_with_it() {
    let mut menus = Menus::default();
    let made = [2, 3].map(|number| {
        let made = insert_system_menu(&mut menus)?;
        menus.give_system(Hwnd(number), made);
        Some(made)
    });
    let [Some(gone), Some(left)] = made else { panic!("{made:?}") };
    let alive = |menus: &Menus| [gone.menu, gone.bar, left.menu, left.bar].map(|menu| menus.get(menu.get()).is_some());
    assert_eq!(alive(&menus), [true; 4]);
    menus.destroy_system(Hwnd(2));
    assert_eq!(alive(&menus), [false, false, true, true]);
    menus.destroy_system(Hwnd(4));
    assert_eq!(alive(&menus), [false, false, true, true], "作っていないウィンドウは何も壊さない");
    let shared = menus.shared_system();
    assert!(shared.is_some_and(|made| alive(&menus) == [false, false, true, true] && menus.get(made.menu.get()).is_some()));
    assert_eq!(menus.shared_system(), shared, "初めのシステムメニューは一つ");
}

/// ウィンドウのメニューを壊すと、メニューとサブメニューのハンドルは無効になるが、最上段の項目は外すまで行に残る。
#[test]
fn a_destroyed_bar_keeps_its_row_until_released() {
    let mut menus = Menus::default();
    let sub = menus.insert(Menu { items: vec![plain(3)], ..Menu::default() }).map_or(0, NonZeroU32::get);
    let row = Menu { items: vec![popup(sub, sub), plain(5)], ..Menu::default() };
    let bar = menus.insert(row.clone()).map_or(0, NonZeroU32::get);
    assert_eq!((menus.get(bar), menus.bar(bar)), (Some(&row), Some(&row)));
    menus.release(bar);
    assert_eq!(menus.get(bar), Some(&row));
    menus.destroy_attached(bar);
    assert_eq!((menus.get(bar), menus.get(sub), menus.bar(bar)), (None, None, Some(&row)));
    menus.release(bar);
    assert_eq!(menus.bar(bar), None);
    menus.destroy_attached(bar);
    assert_eq!(menus.bar(bar), None);
}

/// 項目をつなぐ操作 (足す・取り替える・つなぎ替える) はどれも、自分か、自分を中に持つメニューをサブメニューにする項目を拒んで何も変えない。他の
/// メニューならつなぐ。
#[test]
fn a_submenu_never_holds_itself() {
    let mut menus = Menus::default();
    let mut insert = |items| menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let low = insert(vec![plain(1)]);
    let top = insert(vec![popup(low, low)]);
    let free = insert(Vec::new());
    let before = menus.get(low).cloned();
    for sub in [low, top] {
        assert_eq!(menus.insert_item(low, 0, popup(7, sub)), Err(User32Case::SubmenuInsideItself));
        assert_eq!(menus.change_item(low, 0, Fields { sub: Some(sub), ..Fields::default() }), Err(User32Case::SubmenuInsideItself));
        assert_eq!(menus.get(low), before.as_ref());
    }
    assert_eq!(menus.change_item(low, 0, Fields { sub: Some(free), ..Fields::default() }), Ok(()));
    assert_eq!(menus.insert_item(free, 0, popup(top, top)), Err(User32Case::SubmenuInsideItself));
    assert_eq!(menus.insert_item(free, 0, plain(2)), Ok(()));
}

/// 名前を知らない項目は、欄を書き換えて作った項目には無い (名前もビットマップも無ければ区切りになる)。システムメニューの、区切りでない項目だけ。
#[test]
fn only_system_items_have_unknown_names() {
    let texts = [None, Some(None), Some(Some(Vec::new())), Some(Some(vec![0x61]))];
    for text in texts {
        for bitmap in [None, Some(0), Some(9)] {
            for kind in [0u32, 0x20, 0x100, 0x200, 0x800].into_iter().filter_map(Kind::of) {
                let item = Item::new(Fields { text: text.clone().map(Label::of), bitmap, kind: Some(kind), marks: Some(Marks::default()), ..Fields::default() });
                assert!(!item.unnamed(), "{item:?}");
            }
        }
    }
    let known = super::system::SYSTEM_ITEMS.map(|id| (id, super::system::system_item(id).unnamed()));
    assert!(known.iter().all(|&(id, unnamed)| unnamed == (id != 0)), "{known:x?}");
}

/// メニューの表の一手。番号は作った順のメニュー。
#[derive(Clone, Copy, Debug)]
enum Op {
    Insert(usize, usize, u32, Option<usize>),
    Change(usize, usize, usize),
    Remove(usize, usize),
    Destroy(usize),
    Attached(usize),
    Release(usize),
}

fn op() -> impl Strategy<Value = Op> {
    let menu = 0..4usize;
    prop_oneof![
        (menu.clone(), 0..5usize, 0..6u32, prop::option::of(menu.clone())).prop_map(|(at, index, id, sub)| Op::Insert(at, index, id, sub)),
        (menu.clone(), 0..5usize, menu.clone()).prop_map(|(at, index, sub)| Op::Change(at, index, sub)),
        (menu.clone(), 0..5usize).prop_map(|(at, index)| Op::Remove(at, index)),
        menu.clone().prop_map(Op::Destroy),
        menu.clone().prop_map(Op::Attached),
        menu.prop_map(Op::Release),
    ]
}

/// 四つの空のメニューの表に `ops` を順に行う。
fn played(ops: &[Op]) -> (Menus, Vec<u32>) {
    let mut menus = Menus::default();
    let handles: Vec<u32> = (0..4).filter_map(|_| menus.insert(Menu::default()).map(NonZeroU32::get)).collect();
    let named = |at: usize| handles.get(at).copied().unwrap_or(0);
    for step in ops {
        match *step {
            Op::Insert(at, index, id, sub) => {
                menus.insert_item(named(at), index, Item { sub: sub.map(named), ..plain(id) }).ok();
            }
            Op::Change(at, index, sub) => {
                if menus.item(named(at), index).is_some() {
                    menus.change_item(named(at), index, Fields { sub: Some(named(sub)), ..Fields::default() }).ok();
                }
            }
            Op::Remove(at, index) => drop(menus.remove_item(named(at), index)),
            Op::Destroy(at) => menus.destroy(named(at)),
            Op::Attached(at) => menus.destroy_attached(named(at)),
            Op::Release(at) => menus.release(named(at)),
        }
    }
    (menus, handles)
}

/// 生きているメニュー `from` から辿れるメニューの全ての項目 (総当たり。輪があると終わらないので深さを切る)。
fn walked<'m>(menus: &'m Menus, from: u32, depth: usize, into: &mut Vec<&'m Item>) {
    assert!(depth <= 4, "メニューに輪がある");
    for item in menus.get(from).into_iter().flat_map(|menu| &menu.items) {
        into.push(item);
        if let Some(sub) = item.sub {
            walked(menus, sub, depth.saturating_add(1), into);
        }
    }
}

/// 番号の範囲の項目は、在る番号のうち最も小さいものを持つメニューの中だけ。同じ番号の二つ目の項目と、他のメニューの項目は含まない (Windows 実機
/// guest/menuradio.golden の twin・owner)。
#[test]
fn radio_ranges_stay_in_the_menu_of_the_lowest_id() {
    let mut menus = Menus::default();
    let mut insert = |items| menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let deep = insert(vec![plain(60), plain(62)]);
    let top = insert(vec![plain(61), popup(100, deep), plain(63), plain(61)]);
    assert_eq!(menus.ids(top).into_iter().collect::<Vec<_>>(), [60, 61, 62, 63, 100]);
    let owned = |first, last| menus.radio_items(top, Range { first, last, by_position: false }).into_iter().map(|member| (member.key, member.owner, member.index)).collect::<Vec<_>>();
    assert_eq!(owned(60, 63), [(60, deep, 0), (62, deep, 1)]);
    assert_eq!(owned(61, u32::MAX), [(61, top, 0), (63, top, 2), (100, top, 1)]);
    assert_eq!(owned(62, 62), [(62, deep, 1)]);
    assert_eq!(owned(64, 99), []);
}

proptest! {
    /// どの操作の列の後も、メニューに輪は無く、番号の組・辿り着けるか・番号の探索は総当たりと一致する。
    #[test]
    fn walking_the_menus_agrees_with_brute_force(ops in prop::collection::vec(op(), 0..40), wanted in 0..6u32) {
        let (menus, handles) = played(&ops);
        for &handle in &handles {
            let mut items = Vec::new();
            walked(&menus, handle, 0, &mut items);
            let ids: Vec<u32> = menus.ids(handle).into_iter().collect();
            let mut want: Vec<u32> = items.iter().map(|item| item.id).collect();
            want.sort_unstable();
            want.dedup();
            prop_assert_eq!(ids, want);
            for &to in &handles {
                prop_assert_eq!(menus.reaches(handle, Target(to)), handle == to || items.iter().any(|item| item.sub == Some(to)));
            }
            prop_assert_eq!(menus.is_submenu(handle), handles.iter().any(|&other| menus.get(other).is_some_and(|menu| menu.items.iter().any(|item| item.sub == Some(handle)))));
            prop_assert_eq!(menus.unmeasured(handle), menus.get(handle).map(|menu| menu.items.iter().any(|item| !item.measured)));
            match menus.find_command(handle, CommandId(wanted)) {
                Err(_) => prop_assert!(menus.get(handle).is_none()),
                Ok(found) => {
                    let found = found.map(|(menu, index)| menus.item(menu, index).map(|item| item.id));
                    prop_assert_eq!(found, items.iter().any(|item| item.id == wanted).then_some(Some(wanted)));
                }
            }
        }
    }

    /// 既定の項目は一つだけで、番号でも位置でも置いた項目を答える。区切りと無い項目は何も変えない。
    #[test]
    fn the_default_item_is_the_one_set(ids in prop::collection::vec((1..5u32, any::<bool>()), 0..6), item in 0..6u32, by_position in any::<bool>()) {
        let mut menus = Menus::default();
        let items: Vec<Item> = ids.iter().map(|&(id, separator)| Item { kind: if separator { Kind::SEPARATOR } else { Kind::default() }, ..plain(id) }).collect();
        let handle = menus.insert(Menu { items: items.clone(), ..Menu::default() }).map_or(0, NonZeroU32::get);
        let chosen = if by_position { Some(sake_num::host_len(item)).filter(|index| *index < items.len()) } else { items.iter().position(|entry| entry.id == item) };
        let chosen = chosen.filter(|index| items.get(*index).is_some_and(|entry| !entry.kind.has(MFT_SEPARATOR)));
        prop_assert_eq!(menus.set_default_item(handle, Chosen { item, by_position }), Ok(chosen.is_some()));
        prop_assert_eq!(menus.default_item(handle, Gmdi(0)).map(|(index, _)| sake_num::host_len(index)), chosen);
        let marked: Vec<usize> = menus.get(handle).into_iter().flat_map(|menu| &menu.items).enumerate().filter(|(_, entry)| entry.state.has(MFS_DEFAULT)).map(|(index, _)| index).collect();
        prop_assert_eq!(marked, chosen.into_iter().collect::<Vec<_>>());
        for index in 0..items.len() {
            let (written, fails) = menus.state_written(handle, index, ItemState::default());
            prop_assert_eq!((written.has(MFS_DEFAULT), fails), (chosen == Some(index), false));
        }
        prop_assert_eq!(menus.set_default_item(handle, Chosen { item: u32::MAX, by_position }), Ok(true));
        prop_assert_eq!(menus.default_item(handle, Gmdi(0)), None);
    }

    /// MENUINFO の欄は、旗のある欄だけが替わり、サブメニューへは旗があるときだけ及ぶ。
    #[test]
    fn whole_fields_reach_submenus_only_when_asked(words in any::<[u32; 5]>(), deep in any::<bool>()) {
        let mut menus = Menus::default();
        let sub = menus.insert(Menu::default()).map_or(0, NonZeroU32::get);
        let top = menus.insert(Menu { items: vec![popup(sub, sub)], ..Menu::default() }).map_or(0, NonZeroU32::get);
        let from = Whole::of(words);
        prop_assert_eq!(from.words(), words);
        let mask = if deep { 0x8000_001F } else { 0x1F };
        menus.set_whole(top, from, Mim(mask));
        prop_assert_eq!(menus.get(top).map(|menu| menu.whole), Some(from));
        prop_assert_eq!(menus.get(sub).map(|menu| menu.whole), Some(if deep { from } else { Whole::default() }));
        prop_assert_eq!(Whole::default().replaced(from, 0), Whole::default());
        prop_assert_eq!(from.plain(), words.iter().take(3).all(|&word| word == 0));
    }
}

proptest! {
    /// ウィンドウごとのシステムメニューは 7 つの項目で、壊すのはそのウィンドウのものだけ。行に残したメニューは書き換えられる。
    #[test]
    fn system_menus_belong_to_their_windows(windows in prop::collection::vec(1..5u32, 0..6), gone in 1..5u32, id in any::<u32>()) {
        let mut menus = Menus::default();
        let shared = menus.shared_system();
        let mut made: Vec<(u32, u32)> = Vec::new();
        for window in windows {
            if let Some(system) = insert_system_menu(&mut menus) {
                menus.destroy_system(Hwnd(window));
                made.retain(|&(other, _)| other != window);
                menus.give_system(Hwnd(window), system);
                made.push((window, system.menu.get()));
            }
        }
        menus.destroy_system(Hwnd(gone));
        for &(window, menu) in &made {
            prop_assert_eq!(menus.is_system(menu), window != gone);
            prop_assert_eq!(menus.system_of(Hwnd(window)).map(|system| system.menu.get()), (window != gone).then_some(menu));
            prop_assert_eq!(menus.get(menu).map(|held| held.items.len()), (window != gone).then_some(7));
        }
        prop_assert_eq!(menus.shared_system(), shared);
        let item = system_item(id);
        prop_assert_eq!(item.unnamed(), id != 0);
        let handle = menus.insert(Menu::default()).map_or(0, NonZeroU32::get);
        menus.destroy_attached(handle);
        prop_assert!(menus.bar_mut(handle).is_some() && menus.get_mut(handle).is_none());
        menus.release(handle);
        prop_assert!(menus.bar_mut(handle).is_none());
    }
}
