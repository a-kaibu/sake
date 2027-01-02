use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::ids::IID_IUNKNOWN;
use super::*;
use crate::factory::makers::tests::{NAME, OUT, memory, out};

struct Held(Class, Vec<Grip>);

impl Table for Held {
    fn class(&self, ComObject(this): ComObject) -> Option<Class> {
        (this == 1).then_some(self.0)
    }

    fn digits(&self, _: ComObject) -> Option<crate::analysis::numbers::rules::Digits> {
        None
    }

    fn grips(&self, _: ComObject) -> Vec<Grip> {
        self.1.clone()
    }
}

fn owners<'a>(table: &'a mut Held, memory: &'a mut BTreeMap<u32, u8>) -> Owners<'a> {
    Owners { table, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

fn classes() -> impl Strategy<Value = Class> {
    prop::sample::select(vec![Class::Factory, Class::Format, Class::Layout, Class::Sign, Class::Params, Class::Substitution, Class::Fallback, Class::Analyzer, Class::Collection, Class::Family, Class::List, Class::Font, Class::FontFace, Class::File, Class::Loader, Class::Strings])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn every_class_answers_unknown(class in classes()) {
        prop_assert!(face_of(class, IID_IUNKNOWN).is_ok());
        prop_assert!(face_of(class, [0; 16]).is_err());
    }

    #[test]
    fn a_query_asks_for_the_face(class in classes(), known in any::<bool>()) {
        let (mut table, mut memory) = (Held(class, Vec::new()), memory());
        let iid: [u8; 16] = if known { IID_IUNKNOWN } else { [0; 16] };
        for (offset, byte) in (0_u32..).zip(iid) {
            memory.insert(NAME.saturating_add(offset), byte);
        }
        let step = QueryInterface::start(owners(&mut table, &mut memory), (ComObject(1), Va::new(NAME), out())).unwrap();
        prop_assert_eq!(matches!(step, Step::Ask(Own::Face(..), _)), known);
        prop_assert_eq!(memory.get(&OUT).copied(), Some(if known && class == Class::Layout { 0xAA } else { 0 }));
    }

    #[test]
    fn the_last_release_releases_the_guests(guests in prop::collection::vec(10_u32..20, 0..4), left in 0_u32..2) {
        let grips = guests.iter().copied().map(Grip::Guest).chain([Grip::Collection(3)]).collect();
        let (mut table, mut memory) = (Held(Class::Layout, grips), memory());
        let Step::Ask(Own::Drop(_), mut next) = Release::start(owners(&mut table, &mut memory), (ComObject(1),)).unwrap() else {
            return Err(TestCaseError::fail("参照を減らす頼みが無い"));
        };
        let mut reply = left;
        let mut released = Vec::new();
        let answer = loop {
            match Release::resume(owners(&mut table, &mut memory), next, reply).unwrap() {
                Step::Ask(Own::Release(object), then) => {
                    released.push(object);
                    next = then;
                    reply = 0;
                }
                Step::Ask(..) => return Err(TestCaseError::fail("他の頼み")),
                Step::Done(answer) => break answer.value,
            }
        };
        prop_assert_eq!(released, if left == 0 { guests } else { Vec::new() });
        prop_assert_eq!(answer, left);
    }
}
