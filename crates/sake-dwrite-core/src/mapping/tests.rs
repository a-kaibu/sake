use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::portable::Portable as _;
use sake_winapi::word::Word;

use super::*;
use crate::collections;
use crate::collections::Model;
use crate::fallback::{Tongue, WESTERN_FALLBACK};
use crate::fonts::Look;
use sake_winapi::guest::Guest;
use crate::factory::makers::tests::{OUT, memory};

/// 代わりの書体の決まりは 1 で、その工場は 2。
struct Held;

impl collections::Table for Held {
    fn collection(&self, _: ComObject) -> Option<(Model, bool)> {
        None
    }

    fn font(&self, _: ComObject) -> Option<Look> {
        None
    }

    fn face(&self, _: ComObject) -> Option<Look> {
        None
    }

    fn face_type(&self, this: ComObject) -> Option<u32> {
        self.face(this).map(|look| look.row.kind)
    }
}

impl Table for Held {
    fn fallback_factory(&self, ComObject(this): ComObject) -> Option<u32> {
        (this == 1).then_some(2)
    }

    fn renewed(&self, factory: u32) -> Option<bool> {
        (factory == 2).then_some(false)
    }
}

fn mapper(memory: &mut BTreeMap<u32, u8>) -> Mapper<'_> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    let machine = &crate::fonts::WESTERN;
    Mapper { table: &Held, fallbacks: &WESTERN_FALLBACK, user: Tongue::Other, machine, files: &[], guest }
}

fn args(source: u32, length: u32) -> Args {
    let number = EnumNumber(400);
    (ComObject(1), ComObject(source), Index(0), DataLength(length), ComObject(0), Va::new(0), number, EnumNumber(0), EnumNumber(5), Va::new(OUT), WordOut::from_slot(u64::from(OUT + 8), Word::Narrow).unwrap(), Va::new(OUT + 16))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn an_empty_range_needs_no_source(source in 0_u32..2) {
        let mut memory = memory();
        let step = MapCharacters::start(mapper(&mut memory), args(source, 0));
        let value = if source == 0 { E_INVALIDARG } else { S_OK };
        prop_assert_eq!(step, Ok(Step::Done(Answer::new(value))));
        prop_assert_eq!(memory.get(&OUT).copied(), Some(0));
    }

    #[test]
    fn a_source_that_answers_the_query_is_refused(length in 1_u32..8) {
        let mut memory = memory();
        let text = OUT + 0x20;
        memory.extend((text..).zip([0x00, 0x4E].repeat(8)));
        let Ok(Step::Ask(Seek::Source { asking, .. }, next)) = MapCharacters::start(mapper(&mut memory), args(9, length)) else {
            return Err(TestCaseError::fail("渡し手を呼ばない"));
        };
        prop_assert_eq!(asking, Asking::Text(0));
        let words = |first: u32, second: u32| Sought::Answered { result: 0, contents: vec![first.to_le_bytes().to_vec(), second.to_le_bytes().to_vec()] };
        let Ok(Step::Ask(Seek::Source { asking, .. }, next)) = MapCharacters::resume(mapper(&mut memory), next, words(text, length)) else {
            return Err(TestCaseError::fail("地域を尋ねない"));
        };
        prop_assert_eq!(asking, Asking::Query);
        prop_assert!(MapCharacters::resume(mapper(&mut memory), next, words(0, 0)).is_err());
    }
}
