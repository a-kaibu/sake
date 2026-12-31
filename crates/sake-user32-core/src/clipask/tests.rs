use proptest::prelude::*;
use sake_winapi::args::{ClipboardFormat, DataLength, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::*;
use crate::clipboard::Data;
use crate::testing::{memory_at, no_strays, thread_of, windows_in};
use crate::window::Family;

const WINDOW: Hwnd = Hwnd(0x20);

fn board_with(formats: &[u32], opened: bool) -> Board<ThreadId, Hwnd> {
    let mut board = Board::default();
    assert!(board.open(thread_of(1), None));
    for format in formats {
        board.place(Format(*format), Data::Delayed);
    }
    if !opened {
        board.close();
    }
    board
}

fn view(board: &Board<ThreadId, Hwnd>) -> View<'_> {
    View { board, thread: thread_of(1) }
}

proptest! {
    #[test]
    fn only_one_thread_opens_the_clipboard(by_window in any::<bool>(), other in 2_u32..6) {
        let windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        let mut board = Board::default();
        let hwnd = if by_window { WINDOW } else { Hwnd(0) };
        let opened = open(Opening { board: &mut board, windows: &windows, strays: no_strays(), thread: thread_of(1) }, (hwnd,));
        prop_assert_eq!(opened, Ok(Answer::new(TRUE)));
        let second = open(Opening { board: &mut board, windows: &windows, strays: no_strays(), thread: thread_of(other) }, (Hwnd(0),));
        prop_assert_eq!(second, Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE)));
    }

    #[test]
    fn the_queries_follow_the_board(formats in proptest::collection::btree_set(1_u32..64, 0..6), probe in 0_u32..64) {
        let list: Vec<u32> = formats.iter().copied().collect();
        let board = board_with(&list, true);
        let held = u32::from(formats.contains(&probe));
        prop_assert_eq!(is_format_available(view(&board), (ClipboardFormat(probe),)), Ok(Answer::new(held)));
        prop_assert_eq!(count_formats(view(&board), ()), Ok(Answer::new(board.count())));
        prop_assert_eq!(sequence_number(view(&board), ()), Ok(Answer::new(board.sequence())));
        prop_assert_eq!(owner(view(&board), ()), Ok(Answer::new(0)));
        prop_assert_eq!(open_window(view(&board), ()), Ok(Answer::new(0)));
        prop_assert_eq!(viewer(view(&board), ()), Ok(Answer::new(0)));
    }

    #[test]
    fn the_enumeration_visits_every_format_once(formats in proptest::collection::btree_set(1_u32..64, 0..6)) {
        let list: Vec<u32> = formats.iter().copied().collect();
        let board = board_with(&list, true);
        let mut after = 0;
        let mut seen = Vec::new();
        for _ in 0..list.len() {
            let next = board.following(Format(after)).map(|format| format.0);
            prop_assert!(next.is_some());
            let next = next.unwrap_or_default();
            prop_assert_eq!(enum_formats(view(&board), (ClipboardFormat(after),)), Ok(Answer::new(next)));
            seen.push(next);
            after = next;
        }
        prop_assert_eq!(enum_formats(view(&board), (ClipboardFormat(after),)), Ok(Answer::fail(WinError::SUCCESS, 0)));
        prop_assert_eq!(seen, list);
        let closed = board_with(&[], false);
        prop_assert_eq!(enum_formats(view(&closed), (ClipboardFormat(0),)), Ok(Answer::fail(NOT_OPEN, 0)));
    }

    #[test]
    fn the_priority_is_the_first_present(held in proptest::collection::btree_set(1_u32..8, 1..4), wanted in proptest::collection::vec(1_u32..8, 0..5)) {
        let list: Vec<u32> = held.iter().copied().collect();
        let board = board_with(&list, true);
        let mut memory = memory_at(0x100, &wanted);
        let count = u32::try_from(wanted.len()).unwrap_or_default();
        let asked = ListView { board: &board, guest: crate::testing::guest_of(&mut memory) };
        let first = wanted.iter().copied().find(|format| held.contains(format)).unwrap_or(u32::MAX);
        prop_assert_eq!(priority_format(asked, (Va::new(0x100), DataLength(count))), Ok(Answer::new(first)));
    }

    #[test]
    fn a_format_name_is_cut_to_the_buffer(name in "[a-z]{1,8}", room in 0_usize..12) {
        let mut atoms = Atoms::default();
        let atom = atoms.register(name.clone().into_bytes(), name.clone().into_bytes());
        prop_assert!(atom.is_some());
        let atom = u32::from(atom.unwrap_or_default());
        let mut memory = memory_at(0x100, &[]);
        let size = DataLength(u32::try_from(room).unwrap_or_default());
        let answer = format_name_a(NameView { atoms: &atoms, guest: crate::testing::guest_of(&mut memory) }, (ClipboardFormat(atom), Va::new(0x100), size));
        if room < 2 {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        } else {
            let written = name.len().min(room.saturating_sub(1));
            prop_assert_eq!(answer, Ok(Answer::new(u32::try_from(written).unwrap_or_default())));
        }
    }

    #[test]
    fn a_window_listens_once(other in 0x30_u32..0x40) {
        let windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        let mut board = board_with(&[], false);
        let listeners = |board: &mut Board<ThreadId, Hwnd>, remove: bool, hwnd: Hwnd| {
            let view = ListenerView { board, windows: &windows, strays: no_strays() };
            if remove { remove_listener(view, (hwnd,)) } else { add_listener(view, (hwnd,)) }
        };
        prop_assert_eq!(listeners(&mut board, true, WINDOW), Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        prop_assert_eq!(listeners(&mut board, false, WINDOW), Ok(Answer::new(TRUE)));
        prop_assert_eq!(listeners(&mut board, false, WINDOW), Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        prop_assert_eq!(listeners(&mut board, true, WINDOW), Ok(Answer::new(TRUE)));
        let gone = Answer::fail(WinError::INVALID_WINDOW_HANDLE, FALSE);
        prop_assert_eq!(listeners(&mut board, false, Hwnd(other)), Ok(gone));
    }
}
