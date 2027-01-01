//! `TranslateMessage` の性質。

use kome::{Instant, InstanceId, ObjectId};
use proptest::prelude::*;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_winapi::portable::MsgAt;
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::guest::Va;
use sake_winapi::word::{FALSE, TRUE};

use super::{Kind, Translating, TranslateMessage, Typed, Typing, WM_CHAR, WM_KEYDOWN, WM_KEYUP, character_message, classify};
use crate::keys::Keys;
use crate::message::{Msg, TickCount};
use crate::queue::{Queue, Queues};
use crate::queued::QueueAsk;
use crate::testing::{guest_of, memory_at, thread_of};

const AT: u32 = 0x1000;

fn message(number: u32, wparam: u64) -> Msg {
    Msg { hwnd: 2, message: number, wparam, lparam: 1, time: TickCount::at(Instant::from_nanos(0)), pt: Point { x: 0, y: 0 } }
}

fn queues() -> Queues<()> {
    let mut queues = Queues::default();
    queues.insert(thread_of(1), Queue::new(ObjectId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1)), Instant::from_nanos(0)));
    queues
}

/// ゲストの MSG (32 ビットの並び) を持つメモリ。
fn memory(typed: Msg) -> BTreeMap<u32, u8> {
    let low = |value: u64| u32::try_from(value).unwrap_or_default();
    memory_at(AT, &[typed.hwnd, typed.message, low(typed.wparam), low(typed.lparam), 0, 0, 0])
}

proptest! {
    /// 文字になりうるのは WM_KEYDOWN だけ。
    #[test]
    fn only_a_key_down_becomes_a_character(number in 0u32..0x200, wparam in 0u64..0x100) {
        let kind = classify(&message(number, wparam));
        let is_key = matches!(kind, Ok(Kind::Key(_)));
        prop_assert_eq!(is_key, number == WM_KEYDOWN);
        if number == WM_KEYUP {
            prop_assert_eq!(kind, Ok(Kind::Done(TRUE)));
        }
    }

    /// 文字は ASCII だけで、他は拒む。
    #[test]
    fn a_character_is_ascii_or_refused(wparam in 0u32..0x200, packet in any::<u16>()) {
        let keys = Keys::default();
        if let Ok(Some(unit)) = (Typing { keys: &keys, packet }).unit(wparam) {
            prop_assert!(unit <= 0x7F);
        }
    }

    /// WM_CHAR は、番号と wParam の他は元のメッセージのまま。
    #[test]
    fn a_character_message_keeps_the_rest(wparam in any::<u64>(), unit in any::<u16>()) {
        let typed = message(WM_KEYDOWN, wparam);
        let made = character_message(typed, unit);
        prop_assert_eq!(made, Msg { message: WM_CHAR, wparam: u64::from(unit), ..typed });
    }

    /// 押した文字のキーは WM_CHAR を列に積んで起こし、TRUE を返す。他のメッセージは列に触れない。
    #[test]
    fn a_typed_key_posts_its_character(number in prop_oneof![Just(WM_KEYDOWN), Just(WM_KEYUP), Just(WM_CHAR)], vk in 0x41u64..0x5B) {
        let mut queues = queues();
        let mut memory = memory(message(number, vk));
        let at = MsgAt::narrow(Va::new(AT));
        let state = Translating { queues: &mut queues, thread: thread_of(1), guest: guest_of(&mut memory) };
        let started = TranslateMessage::<()>::start(state, (at,));
        if number == WM_KEYDOWN {
            let open = matches!(started, Ok(Step::Ask(QueueAsk::Open(thread), Typed::Opened { .. })) if thread == thread_of(1));
            prop_assert!(open);
        } else {
            let value = if number == WM_KEYUP { TRUE } else { FALSE };
            prop_assert_eq!(started, Ok(Step::Done(Answer::new(value))));
        }
    }
}
