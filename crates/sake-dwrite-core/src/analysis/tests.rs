use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Operation, Step};

use super::{AnalyzeLineBreakpoints, Answered, E_INVALIDARG, S_OK, Wanted};
use crate::layout::grips::Grip;
use crate::unknown::ids::Class;
use crate::unknown::{Owners, Table};

pub(super) struct Only;

impl Table for Only {
    fn class(&self, ComObject(this): ComObject) -> Option<Class> {
        (this == 1).then_some(Class::Analyzer)
    }

    fn digits(&self, _: ComObject) -> Option<crate::analysis::numbers::rules::Digits> {
        None
    }

    fn grips(&self, _: ComObject) -> Vec<Grip> {
        Vec::new()
    }
}

pub(super) fn owners<'a>(table: &'a mut Only, memory: &'a mut BTreeMap<u32, u8>) -> Owners<'a> {
    Owners { table, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

proptest! {
    #[test]
    fn arguments_are_checked_before_the_source(this in 1_u32..3, source in 0_u32..3, position in 0_u32..4, length in 0_u32..4, sink in 0_u32..3) {
        let (mut table, mut memory) = (Only, BTreeMap::new());
        let args = (ComObject(this), ComObject(source), Index(position), DataLength(length), ComObject(sink));
        let step = AnalyzeLineBreakpoints::start(owners(&mut table, &mut memory), args);
        match step {
            Err(_) => prop_assert_eq!(this, 2),
            Ok(Step::Done(answer)) => {
                let expected = if source == 0 || sink == 0 { E_INVALIDARG } else { S_OK };
                prop_assert!(answer == Answer::new(expected) && (source == 0 || sink == 0 || length == 0));
            }
            Ok(Step::Ask(Wanted::Before { .. }, _)) => prop_assert!(position > 0 && length > 0),
            Ok(Step::Ask(Wanted::Text { .. }, _)) => prop_assert!(position == 0 && length > 0),
            Ok(Step::Ask(Wanted::Script { .. } | Wanted::Set { .. } | Wanted::Levels { .. } | Wanted::Direction { .. } | Wanted::Locale { .. } | Wanted::Numbers { .. } | Wanted::Substituted { .. } | Wanted::Release { .. }, _)) => return Err(TestCaseError::fail("渡し手を呼ぶ前に受け手を呼んだ")),
        }
    }

    #[test]
    fn a_failure_of_the_source_is_the_answer(result in 0x8000_0000_u32..) {
        let (mut table, mut memory) = (Only, BTreeMap::new());
        let args = (ComObject(1), ComObject(2), Index(0), DataLength(3), ComObject(3));
        let Ok(Step::Ask(_, next)) = AnalyzeLineBreakpoints::start(owners(&mut table, &mut memory), args) else {
            return Err(TestCaseError::fail("渡し手を呼ばない"));
        };
        let step = AnalyzeLineBreakpoints::resume(owners(&mut table, &mut memory), next, Answered { result, contents: Vec::new() });
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(result)));
    }
}
