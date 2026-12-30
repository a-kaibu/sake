//! fd_set、`freeaddrinfo` の列、`shutdown`・`getpeername` の性質。

use sake_winapi::portable::{AddrInfoAt, FdSetAt};
use proptest::prelude::*;
use sake_winapi::alloc::Release;
use sake_winapi::args::{Number, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::World;
use crate::address::calls::tests::{memory, process};
use crate::cases::Ws2_32Case;
use crate::sockets::bound::{Naming, getpeername};
use crate::sockets::free::{Freeing, FreeAddrInfo};
use crate::sockets::halting::shutdown;
use crate::sockets::listed::{is_set, read_set};
use crate::sockets::{Live, Winsock, done, failed};

struct Running<'a> {
    world: &'a mut World,
    changes: &'a mut u32,
}

impl Live for Running<'_> {
    fn winsock(&mut self) -> Winsock<'_> {
        self.world.winsock(1)
    }

    fn changed(&mut self) -> Result<(), Halt> {
        *self.changes = self.changes.wrapping_add(1);
        Ok(())
    }
}

/// `at` から並べた 4 バイトの語のメモリ。
fn words(at: u32, words: &[u32]) -> sake_ordered::BTreeMap<u32, u8> {
    let mut memory = memory(at, u32::try_from(words.len()).unwrap().saturating_mul(4));
    for (place, byte) in (at..).zip(words.iter().flat_map(|word| word.to_le_bytes())) {
        memory.insert(place, byte);
    }
    memory
}

proptest! {
    /// 集合は数と番号の列として読み、入っている番号だけが集合にある。
    #[test]
    fn sets_are_read_back(sockets in proptest::collection::vec(1..50_u32, 0..8), wanted in 1..50_u32) {
        let stored: Vec<u32> = std::iter::once(u32::try_from(sockets.len()).unwrap()).chain(sockets.iter().copied()).collect();
        let mut memory = words(0x100, &stored);
        prop_assert_eq!(read_set(&mut Guest::new(&mut memory, process()), FdSetAt::narrow(Va::new(0x100))), Ok(sockets.clone()));
        prop_assert_eq!(read_set(&mut Guest::new(&mut memory, process()), FdSetAt::narrow(Va::new(0))), Ok(Vec::new()));
        let answer = is_set(Guest::new(&mut memory, process()), (SocketHandle(wanted), FdSetAt::narrow(Va::new(0x100))));
        prop_assert_eq!(answer, Ok(Answer::new(u32::from(sockets.contains(&wanted)))));
    }

    /// 4096 を超える数の集合は扱わない。
    #[test]
    fn large_sets_are_refused(count in 4097..u32::MAX) {
        let mut memory = words(0x100, &[count]);
        prop_assert_eq!(read_set(&mut Guest::new(&mut memory, process()), FdSetAt::narrow(Va::new(0x100))), Err(Halt::Refused(Ws2_32Case::LargeSocketSet.into())));
    }

    /// freeaddrinfo は並びの順に全てのブロックを返し、返せないブロックがあれば扱わない。
    #[test]
    fn every_block_is_released(length in 0..6_u32) {
        let block = |index: u32| 0x1000_u32.wrapping_add(index.wrapping_mul(0x40));
        let mut memory = sake_ordered::BTreeMap::new();
        for index in 0..length {
            let next = if index.wrapping_add(1) < length { block(index.wrapping_add(1)) } else { 0 };
            for (place, byte) in (block(index).wrapping_add(28)..).zip(next.to_le_bytes()) {
                memory.insert(place, byte);
            }
        }
        let first = if length == 0 { 0 } else { block(0) };
        let mut released = Vec::new();
        let mut step = FreeAddrInfo::start(Guest::new(&mut memory, process()), (AddrInfoAt::narrow(Va::new(first)),)).unwrap();
        while let Step::Ask(Release { block }, next) = step {
            released.push(block);
            step = FreeAddrInfo::resume(Guest::new(&mut memory, process()), next, true).unwrap();
        }
        prop_assert_eq!(step, Step::Done(Answer::new(0)));
        prop_assert_eq!(released, (0..length).map(block).collect::<Vec<_>>());
        prop_assert_eq!(FreeAddrInfo::resume(Guest::new(&mut memory, process()), Freeing::narrow(0), false), Err(Halt::Refused(Ws2_32Case::ResolveBadPointer.into())));
    }

    /// つながっていないソケットの getpeername は WSAENOTCONN。shutdown は向きが 2 より大きければ WSAEINVAL で、UDP は起こして 0。
    #[test]
    fn unconnected_sockets(stream in any::<bool>(), how in 0..5_u32) {
        let mut world = World::default();
        let number = world.socket(1, if stream { 1 } else { 2 }).unwrap().value;
        let mut memory = memory(0x100, 20);
        let guest = Guest::new(&mut memory, process());
        let asked = getpeername(Naming { winsock: world.winsock(1), guest }, (SocketHandle(number), Va::new(0x100), Va::new(0x110)));
        prop_assert_eq!(asked, Ok(failed(WinError::WSA_NOT_CONNECTED)));
        let mut changes = 0;
        let answer = shutdown(Running { world: &mut world, changes: &mut changes }, (SocketHandle(number), Number(how))).unwrap();
        let expected = match (how, stream) {
            (3.., _) => failed(WinError::WSA_INVALID),
            (_, true) => failed(WinError::WSA_NOT_CONNECTED),
            (_, false) => done(),
        };
        prop_assert_eq!(answer, expected);
        prop_assert_eq!(changes, u32::from(expected == done()));
    }
}
