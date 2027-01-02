//! 表の引き方と渡し方の性質。


use kome::ProcessId;
use proptest::prelude::*;
use sake_winapi::guest::{Access, Cause, Guest, MemFault, Memory};
use sake_winapi::word::Word;

use super::*;

/// 一つの番地だけに 4 バイトを書けるメモリ。
struct One {
    at: u32,
    written: Vec<u8>,
}

impl Memory for One {
    fn load(&mut self, _: ProcessId, _: Va, _: &mut [u8]) -> Result<(), Halt> {
        Err(fault())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        if at.get() != self.at {
            return Err(fault());
        }
        self.written = bytes.to_vec();
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Err(fault())
    }
}

fn fault() -> Halt {
    Halt::Fault(MemFault { addr: 0, access: Access::Write, cause: Cause::NotPresent })
}

fn table() -> impl Strategy<Value = BTreeMap<u32, u8>> {
    prop::collection::vec((1_u32..6, any::<u8>()), 0..5).prop_map(|entries| entries.into_iter().collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn refused_says_the_first_thing_wrong(running: bool, pointers in prop::collection::vec(prop_oneof![Just(0_u32), 1_u32..], 0..4)) {
        let pointers: Vec<Va> = pointers.into_iter().map(Va::new).collect();
        let found = refused(running, &pointers);
        let null = pointers.iter().any(|pointer| pointer.get() == 0);
        prop_assert_eq!(found, match (running, null) {
            (false, _) => Some(Status::NotInitialized),
            (true, true) => Some(Status::InvalidParameter),
            (true, false) => None,
        });
    }

    #[test]
    fn give_to_writes_the_pointer_in_the_width_of_the_program(wide: bool, made in 0_u32..1000) {
        let mut memory = One { at: 0x2000, written: Vec::new() };
        let mut count = made;
        let mut table = BTreeMap::new();
        let word = if wide { Word::Wide } else { Word::Narrow };
        let out = HandleOut::field(word, Va::new(0x2000));
        give_to(Shelf { made: &mut count, table: &mut table }, &mut Guest::sole(&mut memory), 7_u8, out).map_err(|_| TestCaseError::fail("write"))?;
        let handle = table.keys().next().copied().ok_or_else(|| TestCaseError::fail("no object"))?;
        let expected = if wide { u64::from(handle).to_le_bytes().to_vec() } else { handle.to_le_bytes().to_vec() };
        prop_assert_eq!(memory.written, expected);
    }

    #[test]
    fn held_finds_only_what_is_in_the_table(mut table in table(), handle in 0_u32..7) {
        let expected = table.get(&handle).copied();
        let shared = held(&table, handle).map(Result::<&u8, Status>::copied);
        let mutable = held_mut(&mut table, handle).map(Result::<&mut u8, Status>::copied);
        let expected = match (handle, expected) {
            (0, _) => Ok(Err(Status::InvalidParameter)),
            (_, Some(value)) => Ok(Ok(value)),
            (_, None) => Err(Halt::Refused(GdiplusCase::UnknownObject.into())),
        };
        prop_assert_eq!(shared, expected);
        prop_assert_eq!(mutable, expected);
    }

    #[test]
    fn upcoming_counts_one_more(made: u32) {
        match upcoming(made) {
            Some((handle, next)) => {
                prop_assert!(handle != 0);
                prop_assert_eq!(Some(next), made.checked_add(1));
            }
            None => prop_assert!(next_handle(made).is_none() || made == u32::MAX),
        }
    }

    #[test]
    fn give_adds_an_object_only_when_the_pointer_can_be_written(made in prop_oneof![0_u32..4, Just(u32::MAX)], out in 1_u32..4, object: u8) {
        let mut memory = One { at: 1, written: Vec::new() };
        let (mut count, mut table) = (made, BTreeMap::new());
        let got = give(Shelf { made: &mut count, table: &mut table }, &mut Guest::sole(&mut memory), object, Va::new(out));
        match upcoming(made) {
            None => {
                prop_assert_eq!(got, Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())));
                prop_assert!(table.is_empty());
            }
            Some(_) if out != 1 => {
                prop_assert_eq!(got, Err(fault()));
                prop_assert_eq!(count, made);
                prop_assert!(table.is_empty());
            }
            Some((handle, next)) => {
                prop_assert_eq!(got, Ok(answer(Status::Ok)));
                prop_assert_eq!(count, next);
                prop_assert_eq!(table.get(&handle), Some(&object));
                prop_assert_eq!(memory.written, handle.to_le_bytes().to_vec());
            }
        }
    }
}

/// 番地がそのまま値になるメモリ。
struct Addresses;

impl Memory for Addresses {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        into.copy_from_slice(&at.get().to_le_bytes());
        Ok(())
    }

    fn store(&mut self, _: ProcessId, _: Va, _: &[u8]) -> Result<(), Halt> {
        Err(fault())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Err(fault())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn rows_reads_every_word_in_order(at in 0_u32..1000, count in prop_oneof![0_usize..6, Just(MOST_POINTS + 1)]) {
        let found = rows::<2>(&mut Guest::sole(&mut Addresses), Va::new(at), count);
        if count > MOST_POINTS {
            prop_assert_eq!(found, Err(Halt::Refused(GdiplusCase::ManyPoints.into())));
        } else {
            let expected: Vec<[u32; 2]> = (0..u32::try_from(count).unwrap_or(0)).map(|row| {
                let first = at.saturating_add(row.saturating_mul(8));
                [first, first.saturating_add(4)]
            }).collect();
            prop_assert_eq!(found, Ok(expected));
        }
    }
}

proptest! {
    #[test]
    fn a_list_needs_every_part(first in 0u32..2, second in 0u32..2, at in 0u32..2, count in -3i32..8) {
        let found = Listed { graphics: first, tool: second, at: Va::new(at), count }.items();
        let expected = usize::try_from(count).ok().filter(|count| first != 0 && second != 0 && at != 0 && *count > 0);
        prop_assert_eq!(found, expected.ok_or(Status::InvalidParameter));
    }
}
