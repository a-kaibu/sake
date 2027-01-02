use kome::{Instant, ObjectId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, DataLength, Millis, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::Woken;
use sake_winapi::word::{FALSE, TRUE};

use super::{Benches, ParkWait, park_enter, park_matching, park_wake};
use crate::testing::process;
use crate::ticks::Periods;
use crate::wait::calls::{Clock, Started};
use crate::wait::parking::Parking;

/// 語と比べる値を置く番地。
const WORD: u32 = 0x0041_0000;
const COMPARE: u32 = 0x0041_0010;
/// 語の「待つスレッドがある」印。
const MARK: u32 = 2;

/// 列と、番地からバイトへのメモリと、呼ぶスレッド。
struct Bench {
    parking: Parking<ThreadId, ObjectId>,
    memory: BTreeMap<u32, u8>,
    periods: Periods,
    ids: (kome::ProcessId, ThreadId, ObjectId),
    raised: u32,
}

impl Bench {
    fn new(word: u32) -> Self {
        let (mut kernel, process) = process();
        let thread = kernel.create_thread(process, kome::Start::Ready).unwrap_or_else(|error| panic!("{error:?}"));
        let signal = kernel
            .create_object(process, kome::SignalSpec::new(kome::SignalMode::Consume, 1))
            .unwrap_or_else(|error| panic!("{error:?}"));
        let mut memory: BTreeMap<u32, u8> = (0..32u32).map(|offset| (WORD.wrapping_add(offset), 0)).collect();
        for (offset, byte) in (0u32..).zip(word.to_le_bytes()) {
            memory.insert(WORD.wrapping_add(offset), byte);
        }
        Self { parking: Parking::default(), memory, periods: Periods::default(), ids: (process, thread.0, signal), raised: 0 }
    }

    fn word(&self) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|offset| self.memory.get(&WORD.wrapping_add(u32::try_from(offset).unwrap_or(0))).copied().unwrap_or(0)))
    }
}

impl Benches for Bench {
    fn caller(&self) -> ThreadId {
        self.ids.1
    }

    fn parking(&mut self) -> &mut Parking<ThreadId, ObjectId> {
        &mut self.parking
    }

    fn own_signal(&mut self) -> Result<ObjectId, Halt> {
        self.parking.remember(self.ids.1, self.ids.2);
        Ok(self.ids.2)
    }

    fn raise(&mut self, _: ObjectId) -> Result<(), Halt> {
        self.raised = self.raised.wrapping_add(1);
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.ids.0)
    }

    fn clock(&mut self) -> Clock<'_> {
        Clock { periods: &self.periods, now: Started(Instant::ZERO) }
    }
}

proptest! {
    /// 語や値が見たままのときだけ列に加わる。
    #[test]
    fn a_thread_joins_only_while_the_word_is_as_seen(word in 0u32..4, expected in 0u32..4) {
        let mut bench = Bench::new(word);
        let answer = park_enter(&mut bench, (Va::new(WORD), Number(expected), Number(word | MARK), Bool32(TRUE)));
        prop_assert_eq!(answer, Ok(Answer::new(u32::from(word == expected))));
        prop_assert_eq!(bench.parking.lines.any_at(WORD), word == expected);

        let mut bench = Bench::new(word);
        for (offset, byte) in (0u32..).zip(expected.to_le_bytes()) {
            bench.memory.insert(COMPARE.wrapping_add(offset), byte);
        }
        let answer = park_matching(&mut bench, (Va::new(WORD), Va::new(COMPARE), DataLength(4)));
        prop_assert_eq!(answer, Ok(Answer::new(u32::from(word == expected))));
        prop_assert_eq!(bench.parking.lines.any_at(WORD), word == expected);
    }

    /// 最後の一つを起こすと語の印が消え、合図が一つ送られる。時間切れでも印が消える。
    #[test]
    fn waking_the_last_thread_clears_the_mark(word in any::<u32>(), timed_out in any::<bool>()) {
        let mut bench = Bench::new(word);
        prop_assert_eq!(park_enter(&mut bench, (Va::new(WORD), Number(word), Number(word | MARK), Bool32(FALSE))), Ok(Answer::new(TRUE)));
        if timed_out {
            let asked = ParkWait::start(&mut bench, (Va::new(WORD), Millis(5), Number(MARK)));
            let Ok(Step::Ask(_, next)) = asked else {
                return Err(TestCaseError::fail("待ちを頼まない"));
            };
            let done = ParkWait::resume(&mut bench, next, Woken::TimedOut);
            prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(FALSE)));
        } else {
            prop_assert_eq!(park_wake(&mut bench, (Va::new(WORD), Number(1), Number(MARK))), Ok(Answer::new(0)));
            prop_assert_eq!(bench.raised, 1);
        }
        prop_assert!(!bench.parking.lines.any_at(WORD));
        prop_assert_eq!(bench.word(), word & !MARK);
    }
}
