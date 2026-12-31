//! SendMessage・SendNotifyMessage・SendMessageTimeout の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{Flags, Hwnd, Lresult, MessageNumber, Millis};
use sake_winapi::guest::Va;
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::word::Word;

use super::calls::{Sending, Turn, send_message_a};
use super::notices::{Deliver, SendNotifyMessage};
use super::timeout::{SendMessageTimeout, Timing};
use super::{ImeDefault, Letter, SendAsk};
use crate::notify::{Notify, notify};
use crate::cases::User32Case;
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::{guest_of, memory_at, thread_of, windows_of};
use crate::windows::Windows;
use crate::wintext::{Roles, carries_text};

/// 呼んだスレッドのウィンドウ (A 版)、別のスレッドのウィンドウ (W 版)、無い番号、呼んだスレッドの既定の IME のウィンドウ。
const OWN: Hwnd = Hwnd(2);
const OTHERS: Hwnd = Hwnd(4);
const GONE: Hwnd = Hwnd(6);
const IME: Hwnd = Hwnd(8);
const OUT: u32 = 0x0001_0000;

struct Held;

impl Roles for Held {
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        match hwnd {
            OWN => Some(Encoding::Ansi),
            OTHERS => Some(Encoding::Wide),
            _ => None,
        }
    }

    fn tab(&self, _: Hwnd) -> bool {
        false
    }
}

impl ComboLists for Held {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Held {
    fn ime_window(&self, hwnd: Hwnd) -> bool {
        hwnd == IME
    }
}

impl ImeDefault for Held {
    fn default_window(&self, hwnd: Hwnd, _: ThreadId) -> Result<bool, User32Case> {
        Ok(hwnd == IME)
    }
}

fn state(windows: &Windows) -> Sending<'_> {
    let strays = Strays { combo: &Held, ime: &Held };
    Sending { thread: thread_of(1), windows, roles: &Held, strays, ime: &Held }
}

fn asked(turn: &Turn) -> Option<SendAsk> {
    match turn {
        Ok(Step::Ask(ask, ())) => Some(*ask),
        Ok(Step::Done(_)) | Err(_) => None,
    }
}

proptest! {
    /// 送り先は、IME のウィンドウなら IME への頼み、在るウィンドウならその持ち主、無いウィンドウは送らない。A 版の関数から W 版の
    /// ウィンドウへの文字のメッセージと、HWND_BROADCAST は扱わない。
    #[test]
    fn a_message_goes_to_its_window(which in 0..5usize, message in 0u32..0x0200, wparam in any::<u64>()) {
        let windows = windows_of(&[(OWN, 1), (OTHERS, 2)]);
        let hwnd = [OWN, OTHERS, GONE, IME, Hwnd(0xFFFF)].get(which).copied().unwrap_or(GONE);
        let letter = Letter { message: MessageNumber(message), wparam: MessageWparam(wparam), lparam: ProcedureLparam { value: wparam, width: Word::Wide } };
        let turn = send_message_a(state(&windows), (hwnd, letter.message, letter.wparam, letter.lparam));
        let wanted = match hwnd {
            IME => Some(SendAsk::Ime { api: "SendMessageA", letter }),
            OWN => Some(SendAsk::Window { api: "SendMessageA", owner: thread_of(1), hwnd, letter }),
            OTHERS if !carries_text(message) => Some(SendAsk::Window { api: "SendMessageA", owner: thread_of(2), hwnd, letter }),
            _ => None,
        };
        prop_assert_eq!(asked(&turn), wanted);
        if hwnd == Hwnd(0xFFFF) {
            prop_assert_eq!(turn.err(), Some(Halt::Refused(User32Case::Broadcast.into())));
        }
    }

    /// 知らせは、在るウィンドウへ持ち主を添えて届けるか、番号の決まりで断る。
    #[test]
    fn a_notify_follows_its_number(message in 0u32..0x0600, lparam in 0u64..2) {
        let windows = windows_of(&[(OWN, 1), (OTHERS, 2)]);
        let letter = Letter { message: MessageNumber(message), wparam: MessageWparam(1), lparam: ProcedureLparam { value: lparam, width: Word::Narrow } };
        let turn = SendNotifyMessage::<false>::start(state(&windows), (OWN, letter.message, letter.wparam, letter.lparam));
        match notify(message, lparam == 0) {
            Notify::Sends => {
                let delivered = matches!(turn, Ok(Step::Ask(ask, ())) if ask == Deliver { api: "SendNotifyMessageA", owner: thread_of(1), hwnd: OWN, letter });
                prop_assert!(delivered);
            }
            Notify::Fails(_) | Notify::FailsSilently => {
                let refused = matches!(turn, Ok(Step::Done(answer)) if answer.value == 0);
                prop_assert!(refused);
            }
            Notify::Unmeasured => prop_assert!(turn.is_err()),
        }
    }

    /// 手続きの答えは `out` に書き、無いウィンドウは 0 を書く。
    #[test]
    fn a_timeout_writes_the_result(reply: u32, gone: bool) {
        let windows = windows_of(&[(OWN, 1)]);
        let mut memory = memory_at(OUT, &[u32::MAX]);
        let hwnd = if gone { GONE } else { OWN };
        let args = (hwnd, MessageNumber(0x0400), MessageWparam(0), ProcedureLparam { value: 0, width: Word::Narrow }, Flags(0), Millis(10), Va::new(OUT));
        let view = Timing { sending: state(&windows), guest: guest_of(&mut memory) };
        let turn = SendMessageTimeout::<false>::start(view, args);
        if !gone {
            let Ok(Step::Ask(_, out)) = turn else { panic!("手続きを呼ぶ") };
            let view = Timing { sending: state(&windows), guest: guest_of(&mut memory) };
            let done = matches!(SendMessageTimeout::<false>::resume(view, out, Lresult(reply)), Ok(Step::Done(answer)) if answer.value == 1);
            prop_assert!(done);
        }
        let written: Vec<u8> = (OUT..OUT + 4).filter_map(|at| memory.get(&at).copied()).collect();
        prop_assert_eq!(written, if gone { 0 } else { reply }.to_le_bytes().to_vec());
    }
}
