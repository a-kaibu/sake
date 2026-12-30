//! 実機の記録 (guest/userask.golden) の並びと、どの引数でも成り立つ性質の試験。

use std::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use sake_ordered::BTreeMap;
use proptest::prelude::{Just, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_winapi::args::{Flags, Handle, Hwnd, MessageNumber, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use super::filter::{Entry, MessageFilter, View, change_window_message_filter, change_window_message_filter_ex};
use super::{get_pointer_type, is_immersive_process, translate_mdi_sys_accel, wait_for_input_idle};
use crate::send::Windows;

const AT: u32 = 0x1000;
const WINDOW: Hwnd = Hwnd(0x10);
/// 試験のメモリを持つプロセス。
const INSTANCE: InstanceId = InstanceId::new(1);

/// 一つのスレッドの一つのウィンドウ。
struct One(ThreadId);

impl Windows for One {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        (hwnd == WINDOW).then_some(self.0)
    }
}

fn memory(words: [u32; 2]) -> BTreeMap<u32, u8> {
    (AT..).zip(words.into_iter().flat_map(u32::to_le_bytes)).collect()
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> Vec<u8> {
    (at..).take(4).filter_map(|addr| memory.get(&addr).copied()).collect()
}

/// 戻り値・最後のエラー・ExtStatus。
fn filtered(filter: &mut MessageFilter, hwnd: Hwnd, message: u32, action: u32, size: u32) -> Result<(u32, Option<u32>, Vec<u8>), Halt> {
    let thread = ThreadId::saved(1, NonZeroU32::MIN, INSTANCE);
    let mut bytes = memory([size, u32::MAX]);
    let view = View { windows: &One(thread), thread, desktop: Hwnd(1), filter, guest: Guest::sole(&mut bytes) };
    let answer = change_window_message_filter_ex(view, (hwnd, MessageNumber(message), Flags(action), Va::new(AT)))?;
    Ok((answer.value, answer.error.map(WinError::number), word(&bytes, AT + 4)))
}

fn status(value: u32) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

#[test]
fn window_filter_status_tells_repeats() {
    let mut filter = MessageFilter::default();
    for (action, code) in [(1, 0), (1, 1), (2, 0), (2, 2)] {
        assert_eq!(filtered(&mut filter, WINDOW, 0x400, action, 8), Ok((1, None, status(code))));
    }
}

proptest! {
    #[test]
    fn idle_waits_answer_by_handle(handle in prop_oneof![Just(0u32), Just(u32::MAX), 1u32..100], timeout in any::<u32>()) {
        let answer = wait_for_input_idle((), (Handle(handle), Number(timeout)));
        match handle {
            0 => prop_assert_eq!(answer.map(|answer| answer.value), Ok(u32::MAX)),
            u32::MAX => prop_assert_eq!(answer.map(|answer| answer.value), Ok(u32::MAX)),
            _ => prop_assert!(answer.is_err()),
        }
    }

    /// 失敗の答えは ExtStatus と表を変えない。
    #[test]
    fn window_filter_answers(message in any::<u32>(), action in 0u32..5, size in 0u32..16, other in any::<bool>()) {
        let mut filter = MessageFilter::default();
        let hwnd = if other { Hwnd(0x20) } else { WINDOW };
        match filtered(&mut filter, hwnd, message, action, size) {
            Ok((1, None, code)) => {
                prop_assert!(!other && size == 8 && message <= 0xFFFF && action == 1);
                prop_assert_eq!(code, status(0));
            }
            Ok((value, error, code)) => {
                prop_assert_eq!(value, 0);
                prop_assert_eq!(error, Some(if other { 1400 } else { 87 }));
                prop_assert_eq!(code, status(u32::MAX));
            }
            Err(_) => prop_assert!(!other && size == 8 && (action == 2 || (action == 0 && message == 0))),
        }
    }

    #[test]
    fn process_entry_reads_back(message in any::<u16>(), removed in any::<bool>()) {
        let entry = if removed { Entry::Removed } else { Entry::Added };
        let mut filter = MessageFilter::default();
        filter.set(message, Entry::Added);
        filter.set(message, entry);
        prop_assert_eq!(filter.entry(MessageNumber(u32::from(message))), Some(entry));
    }

    #[test]
    fn immersive_process_answers_by_handle(handle in any::<u32>()) {
        match is_immersive_process((), (Handle(handle),)) {
            Ok(Answer { value: 0, .. }) => prop_assert!(handle == 0 || handle == u32::MAX),
            _ => prop_assert!(handle != 0 && handle != u32::MAX),
        }
    }

    #[test]
    fn mdi_accel_needs_a_client(client in any::<u32>()) {
        let answer = translate_mdi_sys_accel((), (Hwnd(client), Ptr::new(u64::from(AT))));
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), (client == 0).then_some(0));
    }

    #[test]
    fn pointer_type_answers_only_the_mouse(id in any::<u32>()) {
        let mut bytes = memory([0, 0]);
        let answer = get_pointer_type(Guest::sole(&mut bytes), (Number(id), Va::new(AT)));
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(u32::from(id == 1)));
        prop_assert_eq!(word(&bytes, AT), status(if id == 1 { 4 } else { 0 }));
    }
}

proptest! {
    /// 足すのは何度でも TRUE で、除けるのは足してある間だけ。
    #[test]
    fn the_process_filter_answers(steps in proptest::collection::vec(1u32..=2, 1..8), message in 0u32..0x1_0000) {
        let thread = ThreadId::saved(1, NonZeroU32::MIN, INSTANCE);
        let mut filter = MessageFilter::default();
        let mut bytes = memory([0, 0]);
        let mut entry = None;
        for flag in steps {
            let view = View { windows: &One(thread), thread, desktop: Hwnd(1), filter: &mut filter, guest: Guest::sole(&mut bytes) };
            let answer = change_window_message_filter(view, (MessageNumber(message), Flags(flag)));
            let expected = match (flag, entry) {
                (1, _) | (_, Some(Entry::Added)) => Some(1),
                (_, Some(Entry::Removed)) => Some(0),
                (_, None) => None,
            };
            prop_assert_eq!(answer.ok().map(|answer| answer.value), expected);
            if flag == 1 {
                entry = Some(Entry::Added);
            } else if entry == Some(Entry::Added) {
                entry = Some(Entry::Removed);
            }
        }
    }
}
