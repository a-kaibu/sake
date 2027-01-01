//! 入口の一手の並び。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_winapi::guest::Guest;

use super::*;
use crate::testing::Window;
use crate::wave::deck::Deck;
use crate::wave::decks::Waited;

/// 番号 1 のスレッド。
fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

/// 借りる状態の持ち主。
#[derive(Default)]
struct Held {
    waves: WaveDecks,
    movies: Movies,
    mci: Mci,
}

impl Held {
    fn desk<'a>(&'a mut self, memory: &'a mut Window) -> Desk<'a> {
        Desk {
            guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))),
            waves: &mut self.waves,
            movies: &mut self.movies,
            mci: &mut self.mci,
            thread: thread(),
            now: Instant::ZERO,
            audible: false,
            no_output: false,
            code_page: CodePage::Western,
            wide: false,
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_wait_for_the_end_makes_its_signal_once(id in 1_u32..20) {
        let mut held = Held::default();
        let mut memory = Window::default();
        let mut deck = Deck::new(thread(), String::from("se"), None);
        deck.travel = crate::wave::play::Travel::Playing { anchor: Instant::ZERO, base: 0 };
        held.waves.insert(id, deck);
        let signal = ObjectId::saved(id, NonZeroU32::MIN, InstanceId::new(1));
        let first = wave::wait(&mut held.desk(&mut memory), id, Waited::Answer);
        let matched1 = matches!(first, Ok(Step::Ask(MciAsk::NewSignal, Next::Signalled { .. })));
        prop_assert!(matched1);
        let made = resumed(&mut held.desk(&mut memory), Next::Signalled { id, then: Waited::Answer }, MciReply::Signal(signal));
        let matched2 = matches!(made, Ok(Step::Ask(MciAsk::Wait(_), Next::Woken(Waited::Answer))));
        prop_assert!(matched2);
        let again = wave::wait(&mut held.desk(&mut memory), id, Waited::Answer);
        let matched3 = matches!(again, Ok(Step::Ask(MciAsk::Reset(_), Next::Lowered { .. })));
        prop_assert!(matched3);
        let woken = resumed(&mut held.desk(&mut memory), Next::Woken(Waited::Answer), MciReply::Woken(Woken::Signaled(0)));
        let matched4 = matches!(woken, Ok(Step::Done(_)));
        prop_assert!(matched4);
        let crossed = resumed(&mut held.desk(&mut memory), Next::Woken(Waited::Answer), MciReply::Done);
        prop_assert!(crossed.is_err());
        prop_assert!(wave::wait(&mut held.desk(&mut memory), id.wrapping_add(1), Waited::Answer).is_err());
    }
}
