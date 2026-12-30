//! 列の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{GetInputState, PostQuitMessage, QueueAsk, Queuing, Quitting, SetKeyboardState, SetMessageExtraInfo};
use crate::keys::Keys;
use crate::queue::{Queue, Queues};
use crate::testing::{guest_of, memory_at, thread_of};
use kome::{Instant, InstanceId, ObjectId};
use sake_winapi::guest::Va;

const BYTES: u32 = 0x0001_0000;

fn opened(queues: &mut Queues<()>) -> ObjectId {
    let wake = ObjectId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    queues.insert(thread_of(1), Queue::new(wake, Instant::from_nanos(0)));
    wake
}

fn state<'a>(queues: &'a mut Queues<()>, memory: &'a mut sake_ordered::BTreeMap<u32, u8>) -> Queuing<'a, ()> {
    Queuing { queues, thread: thread_of(1), now: Instant::from_nanos(0), guest: guest_of(memory) }
}

proptest! {
    /// PostQuitMessage は列に印を立ててから起こす。
    #[test]
    fn a_quit_is_marked_and_wakes(code: u32) {
        let (mut queues, mut memory) = (Queues::default(), sake_ordered::BTreeMap::new());
        let first = PostQuitMessage::<()>::start(state(&mut queues, &mut memory), (Number(code),));
        prop_assert!(matches!(first, Ok(Step::Ask(QueueAsk::Open(_), Quitting::Opened(kept))) if kept == code));
        let wake = opened(&mut queues);
        let marked = PostQuitMessage::<()>::resume(state(&mut queues, &mut memory), Quitting::Opened(code), ());
        prop_assert!(matches!(marked, Ok(Step::Ask(QueueAsk::Wake(_, woken), Quitting::Woken)) if woken == wake));
        let done = PostQuitMessage::<()>::resume(state(&mut queues, &mut memory), Quitting::Woken, ());
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(0)));
    }

    /// 追加の語は、前の値を返して置き換える。
    #[test]
    fn extra_information_returns_the_previous_value(first: u32, second: u32) {
        let (mut queues, mut memory) = (Queues::default(), sake_ordered::BTreeMap::new());
        opened(&mut queues);
        for (value, previous) in [(first, 0), (second, first)] {
            let done = SetMessageExtraInfo::<()>::resume(state(&mut queues, &mut memory), value, ());
            prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(previous)));
        }
    }

    /// 同期のキーの状態は、配列の 0x80 と 0x01 のビットだけになる。
    #[test]
    fn the_keyboard_state_keeps_the_two_bits(words in prop::collection::vec(any::<u32>(), 8)) {
        let mut queues = Queues::default();
        let mut memory = memory_at(BYTES, &words);
        opened(&mut queues);
        let mut bytes = [0_u8; 256];
        for (at, byte) in bytes.iter_mut().enumerate().take(32) {
            *byte = words.get(at / 4).map_or(0, |word| word.to_le_bytes().get(at % 4).copied().unwrap_or(0));
        }
        for at in 32..256_u32 {
            memory.insert(BYTES.wrapping_add(at), 0);
        }
        let asked = SetKeyboardState::<()>::start(state(&mut queues, &mut memory), (Va::new(BYTES),));
        let Ok(Step::Ask(QueueAsk::Open(_), kept)) = asked else { return Err(TestCaseError::fail("列を開く頼みでない")) };
        let done = SetKeyboardState::<()>::resume(state(&mut queues, &mut memory), kept, ());
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(TRUE)));
        prop_assert!(queues.get(&thread_of(1)).is_some_and(|queue| queue.keys == Keys::set_from(bytes)));
    }

    /// キーもボタンも列に無ければ FALSE。
    #[test]
    fn input_is_reported_from_the_queue(value: u32) {
        let (mut queues, mut memory) = (Queues::default(), sake_ordered::BTreeMap::new());
        opened(&mut queues);
        let done = GetInputState::<()>::resume(state(&mut queues, &mut memory), (), ());
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(FALSE)), "{value}");
    }
}
