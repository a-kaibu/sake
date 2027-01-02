use proptest::prelude::*;
use sake_winapi::args::Number;

use super::{Attaching, alloc_console, attach_console, free_console};
use crate::console::{Console, Consoles};

const OWN: u32 = 8;
const PEER: u32 = 12;

struct Processes {
    consoles: Consoles,
    own: Console,
    peer: Console,
}

impl Attaching for Processes {
    fn own(&mut self) -> (&mut Console, &mut Consoles) {
        (&mut self.own, &mut self.consoles)
    }

    fn oem(&self) -> u32 {
        437
    }

    fn exe_path(&self) -> String {
        "C:\\a.exe".to_owned()
    }

    fn peer(&self, pid: u32) -> Option<Console> {
        match pid {
            OWN => Some(self.own.inherited()),
            PEER => Some(self.peer.inherited()),
            _ => None,
        }
    }

    fn parent(&self) -> Option<u32> {
        Some(PEER)
    }
}

proptest! {
    /// どの順に呼んでも、付いているコンソールは一つまで: 付いている間の Alloc と Attach は失敗し、外してからは成功しうる。
    #[test]
    fn a_process_holds_at_most_one_console(steps in proptest::collection::vec(0u8..5, 0..12), peer_has in any::<bool>()) {
        let mut state = Processes { consoles: Consoles::default(), own: Console::default(), peer: Console::default() };
        let mut held = false;
        if peer_has {
            prop_assert!(state.peer.open(&mut state.consoles, 437));
        }
        for step in steps {
            let (answer, expected) = match step {
                0 => (alloc_console(&mut state, ()), !held),
                1 => (free_console(&mut state, ()), true),
                2 => (attach_console(&mut state, (Number(u32::MAX),)), !held && peer_has),
                3 => (attach_console(&mut state, (Number(PEER),)), !held && peer_has),
                _ => (attach_console(&mut state, (Number(OWN),)), false),
            };
            prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(expected)));
            held = match step {
                1 => false,
                _ => held || expected,
            };
            prop_assert_eq!(state.own.is_attached(), held);
        }
    }
}
