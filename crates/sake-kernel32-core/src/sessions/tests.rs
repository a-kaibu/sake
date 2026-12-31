use sake_winapi::encoding::Encoding;
use sake_winapi::word::Word;
use proptest::prelude::*;

use super::calls::Processes;
use super::{Asked, CONSOLE, CURRENT, Clock, Listing, Names, Refusal, SERVICES, Server, Session, query};

const NAMES: Names<'static> = Names { user: "sake", computer: "SAKE" };
const CLOCK: Clock = Clock { started: 1, now: 2 };

fn forms() -> impl Strategy<Value = Encoding> {
    prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]
}

proptest! {
    #[test]
    fn the_current_session_is_the_console(kind in 0..40u32, form in forms()) {
        let ask = |session| query(Asked { session, kind, form }, &NAMES, &CLOCK);
        prop_assert_eq!(ask(CURRENT), ask(CONSOLE));
    }

    #[test]
    fn only_the_two_sessions_exist(id in 2..CURRENT, kind in 0..31u32, form in forms()) {
        prop_assert_eq!(Session::of(id), None);
        let answered = query(Asked { session: id, kind, form }, &NAMES, &CLOCK).is_ok();
        prop_assert_eq!(answered, kind == 4);
    }

    #[test]
    fn answers_have_the_sizes_of_their_structures(session in prop_oneof![Just(SERVICES), Just(CONSOLE)], form in forms()) {
        let len = |kind| query(Asked { session, kind, form }, &NAMES, &CLOCK).map(|answer| answer.bytes.len());
        let sizes = match form {
            Encoding::Ansi => [0x4B0, 144, 160, 0x350],
            Encoding::Wide => [0x900, 216, 232, 0x684],
        };
        for (kind, size) in (23..=26).zip(sizes) {
            prop_assert_eq!(len(kind), Ok(size));
        }
        prop_assert_eq!(len(31), Err(Refusal::InvalidParameter));
    }

    #[test]
    fn listed_names_lie_inside_the_block(base in 0..0x8000_0000u32, form in forms()) {
        let bytes = Listing { base, form, width: Word::Narrow }.bytes();
        for (at, session) in [(4, Session::Services), (16, Session::Console)] {
            let word = bytes.get(at..).and_then(|rest| rest.first_chunk::<4>()).unwrap();
            let offset = usize::try_from(u32::from_le_bytes(*word).checked_sub(base).unwrap()).unwrap();
            let found = bytes.get(offset..).is_some_and(|rest| rest.starts_with(&form.spelled(session.station())));
            prop_assert!(found);
        }
    }

    #[test]
    fn dot_and_unknown_names_are_not_local(name in "[a-z]{2,12}") {
        let units: Vec<u16> = name.encode_utf16().collect();
        prop_assume!(name != "localhost" && name != "sake");
        prop_assert_eq!(Server::named(&units, "SAKE"), Server::Remote);
        prop_assert_eq!(Server::named(&[u16::from(b'.')], "SAKE"), Server::Dot);
        prop_assert_eq!(Server::named(&[], "SAKE"), Server::Local);
    }

    #[test]
    fn own_processes_are_in_the_console(id in 0x100..0x10000u32) {
        let running = [id & !3];
        prop_assert_eq!(Processes(&running).session_of(id), Some(CONSOLE));
    }

    #[test]
    fn states_follow_the_sessions(id in 0..2u32) {
        let session = Session::of(id).unwrap();
        prop_assert_eq!(session.id(), id);
        prop_assert_eq!(session.state() == 0, id == CONSOLE);
    }
}
