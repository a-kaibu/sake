use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::sessions::{Clock, Server};
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Close, Enumerate, Free, Open, Query, Querying, Servers, Serving};
use crate::ask::Block;
use sake_winapi::alloc::Release;

/// 出力先の二つの語 (4096 と 4100) と名前 (4200) と、ヒープのブロックに使う場所 (8192)。
fn memory() -> BTreeMap<u32, u8> {
    (4096..4096 + 4096 + 4096).map(|address| (address, 0)).collect()
}

const BLOCK: u32 = 8192;

fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(core::array::from_fn(|index| memory.get(&at.saturating_add(u32::try_from(index).unwrap_or(0))).copied().unwrap_or(0)))
}

fn querying<'a>(memory: &'a mut BTreeMap<u32, u8>, servers: &'a Servers) -> Querying<'a> {
    Querying { guest: guest(memory), servers, clock: Clock { started: 1, now: 2 } }
}

fn done<A, N>(step: Result<Step<A, N>, Halt>) -> Option<Answer> {
    match step {
        Ok(Step::Done(answer)) => Some(answer),
        _ => None,
    }
}

fn open(memory: &mut BTreeMap<u32, u8>, servers: &mut Servers, name: u32, handle: u32) -> Option<Answer> {
    let Ok(Step::Ask(Block { size: 4 }, next)) = Open::<false>::start(Serving { guest: guest(memory), servers }, (Va::new(name),)) else { return None };
    done(Open::<false>::resume(Serving { guest: guest(memory), servers }, next, Some(handle)))
}

proptest! {
    #[test]
    fn opening_and_closing_a_server(name in "(\\.|localhost|SAKE|sake|[a-z]{1,8})", handle in 1u32..0x10000, other in 0x20000u32..0x30000) {
        let (mut memory, mut servers) = (memory(), Servers::default());
        for (at, byte) in (4200..).zip(name.bytes().chain([0])) {
            memory.insert(at, byte);
        }
        let units: Vec<u16> = name.encode_utf16().collect();
        prop_assert_eq!(open(&mut memory, &mut servers, 4200, handle), Some(Answer::fail(WinError::SUCCESS, handle)));
        prop_assert_eq!(servers.of(Va::new(handle)), Ok(Server::named(&units, "SAKE")));
        prop_assert!(servers.of(Va::new(other)).is_err());
        let unopened = Close::start(Serving { guest: guest(&mut memory), servers: &mut servers }, (Va::new(other),));
        prop_assert!(unopened.is_err());
        let Ok(Step::Ask(Release { block }, next)) = Close::start(Serving { guest: guest(&mut memory), servers: &mut servers }, (Va::new(handle),)) else {
            return Err(TestCaseError::fail("閉じられない"));
        };
        prop_assert_eq!(block, handle);
        prop_assert_eq!(done(Close::resume(Serving { guest: guest(&mut memory), servers: &mut servers }, next, true)), Some(Answer::new(0)));
        prop_assert!(servers.of(Va::new(handle)).is_err());
        prop_assert_eq!(done(Close::start(Serving { guest: guest(&mut memory), servers: &mut servers }, (Va::new(0),))), Some(Answer::new(0)));
    }

    #[test]
    fn freeing_memory(address in any::<u32>(), freed in any::<bool>()) {
        let (mut memory, mut servers) = (memory(), Servers::default());
        let first = Free::start(Serving { guest: guest(&mut memory), servers: &mut servers }, (Va::new(address),));
        match first {
            Ok(Step::Ask(Release { block }, next)) => {
                prop_assert_eq!(block, address);
                let answer = done(Free::resume(Serving { guest: guest(&mut memory), servers: &mut servers }, next, freed));
                prop_assert_eq!(answer, freed.then(|| Answer::new(0)));
            }
            other => prop_assert!(address == 0 && done(other) == Some(Answer::new(0))),
        }
    }

    #[test]
    fn listing_sessions(reserved in 0u32..2, version in 0u32..3, heap in any::<bool>(), null in any::<bool>()) {
        let (mut memory, servers) = (memory(), Servers::default());
        let out = if null { Va::new(0) } else { Va::new(4096) };
        let args = (Va::new(0), Number(reserved), Number(version), out, Va::new(4100));
        let first = Enumerate::<true>::start(querying(&mut memory, &servers), args);
        if null {
            prop_assert_eq!(done(first), Some(Answer::fail(WinError::WTS_NULL_OUT, 0)));
        } else if reserved != 0 || version != 1 {
            prop_assert_eq!(done(first), Some(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        } else {
            let Ok(Step::Ask(Block { size }, next)) = first else { return Err(TestCaseError::fail("一覧を作らない")) };
            let second = Enumerate::<true>::resume(querying(&mut memory, &servers), next, heap.then_some(BLOCK));
            prop_assert_eq!(second.is_ok(), heap);
            if heap {
                prop_assert_eq!(done(second), Some(Answer::fail(WinError::SUCCESS, 1)));
                prop_assert_eq!((word(&memory, 4096), word(&memory, 4100)), (BLOCK, 2));
                let name = word(&memory, BLOCK.saturating_add(4));
                prop_assert!((BLOCK..BLOCK.saturating_add(size)).contains(&name));
            }
        }
    }

    #[test]
    fn asking_about_a_session(session in 0u32..4, kind in 0u32..34) {
        let (mut memory, servers) = (memory(), Servers::default());
        let args = (Va::new(0), Number(session), Number(kind), Va::new(4096), Va::new(4100));
        let first = Query::<false>::start(querying(&mut memory, &servers), args);
        match first {
            Ok(Step::Ask(Block { size }, next)) => {
                let answer = done(Query::<false>::resume(querying(&mut memory, &servers), next, Some(BLOCK)));
                prop_assert!(answer.is_some_and(|answer| answer.value == 1));
                prop_assert_eq!((word(&memory, 4096), word(&memory, 4100)), (BLOCK, size));
            }
            other => {
                prop_assert!(done(other).is_some_and(|answer| answer.value == 0));
                prop_assert_eq!((word(&memory, 4096), word(&memory, 4100)), (0, 0));
            }
        }
    }
}
