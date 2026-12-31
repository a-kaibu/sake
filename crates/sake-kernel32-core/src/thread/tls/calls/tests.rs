//! 番号の関数を、偽の触る所で呼ぶ。

use proptest::prelude::*;
use sake_winapi::args::Index;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{SlotOwner, tls_alloc, tls_free};
use crate::thread::tls::Slots;

#[derive(Default)]
struct State {
    slots: Slots,
    cleared: Vec<u32>,
}

impl SlotOwner for State {
    fn slots(&mut self) -> &mut Slots {
        &mut self.slots
    }

    fn clear_everywhere(&mut self, index: u32) -> Result<(), Halt> {
        self.cleared.push(index);
        Ok(())
    }
}

proptest! {
    #[test]
    fn a_freed_index_comes_back(taken in 1_u32..40, pick in any::<prop::sample::Index>()) {
        let mut state = State::default();
        for expected in 0..taken {
            prop_assert_eq!(tls_alloc(&mut state, ()), Ok(Answer::new(expected)));
        }
        let freed = u32::try_from(pick.index(usize::try_from(taken).unwrap())).unwrap();
        prop_assert_eq!(tls_free(&mut state, (Index(freed),)), Ok(Answer::new(1)));
        prop_assert_eq!(tls_free(&mut state, (Index(freed),)), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(tls_alloc(&mut state, ()), Ok(Answer::new(freed)));
        prop_assert_eq!(state.cleared, vec![freed]);
    }
}
