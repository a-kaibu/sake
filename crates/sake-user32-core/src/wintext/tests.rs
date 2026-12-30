//! 題名の関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Step};

use super::calls::{Titles, Turn, get_window_text_a, get_window_text_w, is_window_unicode, set_window_text_a};
use super::{Held, Roles, TitleAsk, WM_GETTEXT, WM_SETTEXT};
use crate::cases::User32Case;
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::{thread_of, windows_of};
use crate::windows::Windows;

/// 呼んだスレッドのウィンドウ (A 版)、別のスレッドのウィンドウ (A 版)、無い番号。
const OWN: Hwnd = Hwnd(2);
const OTHERS: Hwnd = Hwnd(4);
const GONE: Hwnd = Hwnd(6);
const BUFFER: u32 = 0x1000;

struct Ansi;

impl Roles for Ansi {
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        (hwnd != GONE).then_some(Encoding::Ansi)
    }

    fn tab(&self, _: Hwnd) -> bool {
        false
    }
}

impl ComboLists for Ansi {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Ansi {
    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

fn state<'a>(memory: &'a mut BTreeMap<u32, u8>, windows: &'a Windows) -> Titles<'a> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    let strays = Strays { combo: &Ansi, ime: &Ansi };
    Titles { guest: Guest::new(memory, process), thread: thread_of(1), windows, roles: &Ansi, strays }
}

fn memory() -> BTreeMap<u32, u8> {
    (BUFFER..BUFFER + 4).map(|at| (at, b'#')).collect()
}

fn windows() -> Windows {
    windows_of(&[(OWN, 1), (OTHERS, 2)])
}

/// 一手が頼んだこと。
fn asked(turn: &Turn) -> Option<TitleAsk> {
    match turn {
        Ok(Step::Ask(ask, ())) => Some(*ask),
        Ok(Step::Done(_)) | Err(_) => None,
    }
}

proptest! {
    /// 大きさが 0 でなければ、送る前に入れ物の先頭を 0 にする。送り先は、呼んだスレッドのウィンドウなら手続き、別のスレッドの
    /// ウィンドウなら別の入れ物での読み出し。無いウィンドウは送らない。
    #[test]
    fn get_text_clears_the_buffer_and_asks_the_owner(which in 0..3usize, size in 0u32..8) {
        let windows = windows();
        let mut memory = memory();
        let hwnd = [OWN, OTHERS, GONE].get(which).copied().unwrap_or(GONE);
        let turn = get_window_text_a(state(&mut memory, &windows), (hwnd, Va::new(BUFFER), DataLength(size)));
        prop_assert_eq!(memory.get(&BUFFER).copied(), Some(if size == 0 { b'#' } else { 0 }));
        prop_assert_eq!(memory.get(&(BUFFER + 1)).copied(), Some(b'#'));
        let wanted = match (hwnd, size) {
            (GONE, _) | (_, 0) => None,
            (OWN, _) => Some(TitleAsk::Send { api: "GetWindowTextA", owner: thread_of(1), hwnd, message: WM_GETTEXT, wparam: size, lparam: BUFFER }),
            _ => Some(TitleAsk::ReadOther { owner: thread_of(2), hwnd, buffer: Va::new(BUFFER), size }),
        };
        prop_assert_eq!(asked(&turn), wanted);
    }

    /// SetWindowText は持ち主の手続きへ WM_SETTEXT を送り、無いウィンドウは 0 とエラーを返す。
    #[test]
    fn set_text_is_sent_to_the_owner(which in 0..3usize, text in any::<u32>()) {
        let windows = windows();
        let mut memory = memory();
        let hwnd = [OWN, OTHERS, GONE].get(which).copied().unwrap_or(GONE);
        let turn = set_window_text_a(state(&mut memory, &windows), (hwnd, Va::new(text)));
        let owner = windows.get(&hwnd).map(|window| window.thread);
        let wanted = owner.map(|owner| TitleAsk::Send { api: "SetWindowTextA", owner, hwnd, message: WM_SETTEXT, wparam: 0, lparam: text });
        prop_assert_eq!(asked(&turn), wanted);
    }

    /// 文字種の違うウィンドウは、入れ物の先頭を消した後で扱わないと答える。
    #[test]
    fn another_encoding_is_refused(size in 1u32..8) {
        let windows = windows();
        let mut memory = memory();
        let turn = get_window_text_w(state(&mut memory, &windows), (OWN, Va::new(BUFFER), DataLength(size)));
        prop_assert_eq!(turn.err(), Some(Halt::Refused(User32Case::OtherEncodingText.into())));
        prop_assert_eq!(memory.get(&(BUFFER + 1)).copied(), Some(0));
    }

    /// IsWindowUnicode は A 版のウィンドウに 0 を返し、無いウィンドウは扱わない。
    #[test]
    fn unicode_is_answered_only_for_windows(number in any::<u32>()) {
        let windows = windows();
        let mut memory = memory();
        let answer = is_window_unicode(state(&mut memory, &windows), (Hwnd(number),));
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), (number != GONE.0).then_some(0));
    }

    /// 写すのは先頭の単位と終わりの 0 だけで、2 バイト文字を含む A 版の題名は途中で切るときだけ扱わない。
    #[test]
    fn titles_copy_a_prefix_and_a_terminator(bytes in prop::collection::vec(any::<u8>(), 0..8), units in prop::collection::vec(any::<u16>(), 0..8), count in 0usize..10) {
        let wide = Held::Wide(units.clone()).copied(count);
        let wanted: Vec<u8> = units.iter().copied().take(count).chain([0]).flat_map(u16::to_le_bytes).collect();
        prop_assert_eq!(wide, Ok(wanted));
        let cut = count != 0 && count < bytes.len() && !bytes.is_ascii();
        let ansi = Held::Ansi(bytes.clone()).copied(count);
        let prefix: Vec<u8> = bytes.iter().copied().take(count).chain([0]).collect();
        prop_assert_eq!(ansi, if cut { Err(User32Case::TruncateDoubleByteTitle) } else { Ok(prefix) });
    }
}

proptest! {
    /// ASCII の字の WM_CHAR は変換されず、他の文字を運ぶメッセージは変換される。
    #[test]
    fn ascii_characters_convert_to_themselves(message in 0_u32..0x400, wparam in any::<u64>()) {
        let answer = super::converts(sake_winapi::args::MessageNumber(message), sake_winapi::portable::MessageWparam(wparam));
        prop_assert_eq!(answer, super::carries_text(message) && !(message == 0x0102 && wparam < 0x80));
    }
}
