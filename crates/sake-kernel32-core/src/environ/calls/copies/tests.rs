//! 写しの関数を、偽の触る所で呼ぶ。

use proptest::prelude::*;
use sake_mem::guest::PageLen;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Copying, free_environment_strings_a, free_environment_strings_w, get_environment_strings_a, get_environment_strings_w};
use crate::codepage::CodePage;
use crate::environ::Environment;
use crate::testing::Bytes;

const BASE: u32 = 0x3_0000;

#[derive(Default)]
struct State {
    environment: Environment,
    memory: Bytes,
    released: Vec<u32>,
}

impl Copying for State {
    fn environment(&mut self) -> &mut Environment {
        &mut self.environment
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn allocate(&mut self, _: PageLen) -> Result<Option<Va>, Halt> {
        Ok(Some(Va::new(BASE)))
    }

    fn release(&mut self, base: Va) -> Result<(), Halt> {
        self.released.push(base.get());
        Ok(())
    }
}

proptest! {
    #[test]
    fn a_copy_is_returned_once(wide in any::<bool>()) {
        let mut state = State::default();
        let get = if wide { get_environment_strings_w } else { get_environment_strings_a };
        let free = if wide { free_environment_strings_w } else { free_environment_strings_a };
        let other = if wide { free_environment_strings_a } else { free_environment_strings_w };
        prop_assert_eq!(get(&mut state, ()), Ok(Answer::new(BASE)));
        prop_assert!(other(&mut state, (Va::new(BASE),)).is_err());
        prop_assert_eq!(free(&mut state, (Va::new(BASE),)), Ok(Answer::new(1)));
        prop_assert!(free(&mut state, (Va::new(BASE),)).is_err());
        prop_assert_eq!(state.released, vec![BASE]);
    }
}
