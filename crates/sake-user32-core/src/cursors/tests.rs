//! カーソルの表と CreateCursor・DestroyCursor・SetCursor の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Coord, Extent, Hicon, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::calls::{Choosing, Creating, SharedCursors, create_cursor, destroy_cursor, set_cursor};
use super::{ARROW, Cursors, Hcursor, IconSize, Picture, Usage, icon_usage};
use crate::classes::Class;
use crate::testing::{guest_of, memory_at, thread_of};

const PLANES: u32 = 0x3_0000;
const SHARED: SharedCursors = SharedCursors { first: 0x0001_0011, count: 3 };

/// 8×1 の白黒のカーソルを作る。
fn make(cursors: &mut Cursors, and: u8, xor: u8) -> Option<Hcursor> {
    let mut memory = memory_at(PLANES, &[u32::from_le_bytes([and, 0, xor, 0])]);
    let view = Creating { cursors, guest: guest_of(&mut memory) };
    let args = (Hinstance(0), Coord(1), Coord(0), Extent(8), Extent(1), Va::new(PLANES), Va::new(PLANES.wrapping_add(2)));
    create_cursor(view, args).ok().map(|answer| Hcursor(answer.value))
}

/// 一つ目のスレッドの借りる状態。
fn choosing<'a>(cursors: &'a mut Cursors, classes: &'a BTreeMap<u16, Class>) -> Choosing<'a> {
    Choosing { cursors, classes, shared: SHARED, thread: thread_of(1) }
}

/// 答えの値。
fn value(answer: Result<Answer, sake_winapi::step::Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    /// 作ったカーソルは新しい奇数のハンドルで、面と熱点を覚える。
    #[test]
    fn a_cursor_keeps_the_planes_it_was_made_from(made in proptest::collection::vec((any::<u8>(), any::<u8>()), 1..5)) {
        let mut cursors = Cursors::default();
        let handles: Vec<Option<Hcursor>> = made.iter().map(|&(and, xor)| make(&mut cursors, and, xor)).collect();
        for (at, (handle, (and, _))) in handles.iter().zip(&made).enumerate() {
            let drawn = handle.and_then(|handle| cursors.drawn(handle));
            prop_assert_eq!(drawn.map(|cursor| (cursor.hot, cursor.and.first().copied())), Some(((1, 0), Some(*and))));
            prop_assert!(handle.is_some_and(|handle| handle.0 % 2 == 1 && cursors.is_created_cursor(handle) && !handles.iter().take(at).any(|before| *before == Some(handle))));
        }
    }

    /// 今のカーソルの DestroyCursor は FALSE で、選ばれなくなったときに消える。
    #[test]
    fn a_destroyed_cursor_lasts_while_it_is_current(and in any::<u8>()) {
        let mut cursors = Cursors::default();
        let classes = BTreeMap::default();
        let made = make(&mut cursors, and, 0).map(|handle| handle.0);
        let Some(made) = made else { return Err(TestCaseError::fail("作らない")) };
        prop_assert_eq!(value(set_cursor(choosing(&mut cursors, &classes), (Hicon(made),))), Some(ARROW.0));
        prop_assert!(!cursors.removable(Hcursor(made)));
        prop_assert_eq!(value(destroy_cursor(choosing(&mut cursors, &classes), (Hicon(made),))), Some(0));
        prop_assert!(cursors.is_created_cursor(Hcursor(made)));
        prop_assert!(set_cursor(choosing(&mut cursors, &classes), (Hicon(made),)).is_err());
        prop_assert_eq!(value(set_cursor(choosing(&mut cursors, &classes), (Hicon(0),))), Some(0));
        prop_assert!(!cursors.is_created_cursor(Hcursor(made)));
        prop_assert_eq!(cursors.of(thread_of(1)), None);
        let gone = destroy_cursor(choosing(&mut cursors, &classes), (Hicon(made),));
        prop_assert_eq!(gone.ok().map(|answer| (answer.value, answer.error)), Some((0, Some(WinError::INVALID_CURSOR_HANDLE))));
    }

    /// 作っていないハンドルは選べない。
    #[test]
    fn an_unmade_cursor_is_not_selected(handle in 0x0003_0001_u32..0x0004_0000) {
        let mut cursors = Cursors::default();
        let classes = BTreeMap::default();
        prop_assert!(set_cursor(choosing(&mut cursors, &classes), (Hicon(handle),)).is_err());
        prop_assert_eq!(cursors.of(thread_of(1)), Some(ARROW));
    }

    /// 共有のハンドルは一つおきに並ぶ。
    #[test]
    fn shared_handles_step_by_two(ahead in 0_u32..12) {
        let inside = SHARED.contains(Hcursor(SHARED.first.wrapping_add(ahead)));
        prop_assert_eq!(inside, ahead % 2 == 0 && ahead < 6);
    }

    /// 共有のカーソルはアイコンの後に並ぶ。
    #[test]
    fn the_cursors_follow_the_icons(icons in 0_u32..8, cursors in 0_u32..8) {
        let handles = (0..icons).map(|_| false).chain((0..cursors).map(|_| true));
        prop_assert_eq!(SharedCursors::after(Hcursor(SHARED.first), handles), SharedCursors { first: SHARED.first.wrapping_add(icons.wrapping_mul(2)), count: cursors });
    }

    /// 資源のアイコンは組と大きさごとに覚え、CreateIcon のアイコンは壊すまで像を持つ。
    #[test]
    fn icons_are_remembered_until_released(module in any::<u32>(), id in any::<u16>()) {
        let mut cursors = Cursors::default();
        prop_assert_eq!((*cursors.shown_mut(thread_of(1)), cursors.count(thread_of(1))), (-1, -1));
        let name = sake_pe::Key::Id(id);
        let shared = cursors.insert_icon(module, name.clone(), IconSize::Default);
        prop_assert_eq!(cursors.shared_icon(module, &name, IconSize::Default), shared);
        prop_assert_eq!(cursors.shared_icon(module, &name, IconSize::Small), None);
        prop_assert_eq!(shared.and_then(|icon| cursors.icon_group(icon)), Some((module, name)));
        prop_assert!(shared.is_some_and(|icon| cursors.is_shared_icon(icon) && cursors.undrawn(icon) && !cursors.is_loaded(icon)));
        let Some(created) = cursors.create_icon(Picture::Folder) else { return Err(TestCaseError::fail("作らない")) };
        prop_assert_eq!(cursors.picture(created).and_then(Picture::size), Some((32, 32)));
        prop_assert_eq!(icon_usage(&BTreeMap::default(), created).ok(), Some(Usage::Free));
        prop_assert_eq!(cursors.held(created), None);
        cursors.hold(created);
        prop_assert_eq!(cursors.held(created), Some(false));
        cursors.window_uses(created);
        prop_assert_eq!(cursors.held(created), Some(true));
        cursors.release(created);
        prop_assert!(cursors.picture(created).is_none() && cursors.held(created).is_none());
        prop_assert!(cursors.make_icon().is_some_and(|made| !cursors.undrawn(made) && made != created));
    }
}
