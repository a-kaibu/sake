//! 名前でウィンドウを探す関数の性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Hwnd, Ansi};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::{Facts, View, find_window, find_window_ex};
use crate::testing::{guest_of, memory_at, windows_in};
use crate::window::Family;
use crate::windows::Windows;

const NAME: u32 = 0x0001_0000;
const TOP: Hwnd = Hwnd(2);
const FIRST: Hwnd = Hwnd(4);
const SECOND: Hwnd = Hwnd(6);

/// アトム 1 の `ONE` だけを登録している。
struct One;

impl Facts for One {
    fn combo_list_window(&self, _: Hwnd) -> bool {
        false
    }
    fn edits_text(&self, _: Hwnd) -> bool {
        false
    }
    fn class_key(&self, atom: u16) -> Option<&[u8]> {
        (atom == 1).then_some(b"ONE".as_slice())
    }
    fn registered(&self, key: &[u8]) -> bool {
        key == b"ONE"
    }
}

fn world(atoms: [u16; 2]) -> Windows {
    let child = |id| Family::Child { parent: TOP, id };
    let mut windows = windows_in([(TOP, 1, Family::Top, vec![FIRST, SECOND]), (FIRST, 1, child(1), Vec::new()), (SECOND, 1, child(2), Vec::new())]);
    for (hwnd, atom) in [(FIRST, atoms[0]), (SECOND, atoms[1])] {
        if let Some(window) = windows.get_mut(hwnd) {
            window.atom = atom;
        }
    }
    windows
}

proptest! {
    /// クラスも題も NULL なら最上位のウィンドウが当たり、無いアトムは当たらない。
    #[test]
    fn the_newest_match_is_found(atom in 2_u32..100) {
        let windows = world([1, 1]);
        let mut memory = memory_at(NAME, &[]);
        let view = View { windows: &windows, facts: &One, code_page: CodePage::Western, guest: guest_of(&mut memory) };
        prop_assert!(find_window::<Ansi>(view, (Va::new(0), Va::new(0))) == Ok(Answer::new(TOP.0)));
        let view = View { windows: &windows, facts: &One, code_page: CodePage::Western, guest: guest_of(&mut memory) };
        prop_assert!(find_window::<Ansi>(view, (Va::new(atom), Va::new(0))) == Ok(Answer::new(0)));
    }

    /// 子は `after` の次から、名前の大文字と小文字を区別せずに探す。
    #[test]
    fn the_next_child_after_is_found(lower in any::<bool>(), from_first in any::<bool>()) {
        let windows = world([1, 1]);
        let name = if lower { *b"one\0" } else { *b"ONE\0" };
        let mut memory = memory_at(NAME, &[u32::from_le_bytes(name)]);
        let view = View { windows: &windows, facts: &One, code_page: CodePage::Western, guest: guest_of(&mut memory) };
        let after = if from_first { FIRST } else { Hwnd(0) };
        let found = if from_first { SECOND } else { FIRST };
        prop_assert!(find_window_ex::<Ansi>(view, (TOP, after, Va::new(NAME), Va::new(0))) == Ok(Answer::new(found.0)));
    }
}
