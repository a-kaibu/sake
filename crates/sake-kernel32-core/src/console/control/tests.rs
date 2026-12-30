//! コンソールの制御の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Bool32, CodePageNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::CodeAt;
use sake_winapi::step::Answer;

use super::{Attached, get_console_cp, get_console_output_cp, get_oem_cp, set_console_cp, set_console_ctrl_handler, set_console_output_cp};
use crate::console::{Console, ConsolePages, Consoles};

struct Process {
    console: Console,
    consoles: Consoles,
}

impl Process {
    fn new(subsystem: u16) -> Process {
        let mut console = Console::default();
        let mut consoles = Consoles::default();
        console.begin(subsystem, &mut consoles, 437);
        Process { console, consoles }
    }
}

impl Attached for Process {
    fn console(&mut self) -> &mut Console {
        &mut self.console
    }

    fn pages(&mut self) -> Option<&mut ConsolePages> {
        self.console.pages(&mut self.consoles)
    }

    fn oem(&self) -> u32 {
        437
    }
}

proptest! {
    #[test]
    fn pages_need_a_console(subsystem in 2_u16..4) {
        let mut process = Process::new(subsystem);
        let missing = Answer::fail(WinError::INVALID_HANDLE, 0);
        let page = if subsystem == 3 { Answer::new(437) } else { missing };
        prop_assert_eq!(get_console_cp(&mut process, ()), Ok(page));
        prop_assert_eq!(get_oem_cp(&mut process, ()), Ok(Answer::new(437)));
        let set = set_console_output_cp(&mut process, (CodePageNumber(932),));
        prop_assert_eq!(set, Ok(if subsystem == 3 { Answer::fail(WinError::SEM_NOT_FOUND, 1) } else { missing }));
        prop_assert_eq!(get_console_output_cp(&mut process, ()), Ok(if subsystem == 3 { Answer::new(932) } else { missing }));
        let refused = set_console_cp(&mut process, (CodePageNumber(42),));
        prop_assert_eq!(refused, Ok(if subsystem == 3 { Answer::fail(WinError::INVALID_PARAMETER, 0) } else { missing }));
    }

    #[test]
    fn only_registered_handlers_can_be_removed(handler in 1_u32..100) {
        let mut process = Process::new(3);
        let at = CodeAt::narrow(Va::new(handler));
        let absent = Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
        prop_assert_eq!(set_console_ctrl_handler(&mut process, (at, Bool32(0))), absent);
        prop_assert_eq!(set_console_ctrl_handler(&mut process, (at, Bool32(1))), Ok(Answer::new(1)));
        prop_assert_eq!(set_console_ctrl_handler(&mut process, (at, Bool32(0))), Ok(Answer::new(1)));
    }
}
