use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Operation, Step};

use super::{AnalyzeScript, E_INVALIDARG, S_OK};
use crate::analysis::{Answered, Wanted};
use crate::layout::grips::Grip;
use crate::unknown::ids::Class;
use crate::unknown::{Owners, Table};

struct Only;

impl Table for Only {
    fn class(&self, ComObject(this): ComObject) -> Option<Class> {
        (this == 1).then_some(Class::Analyzer)
    }

    fn grips(&self, _: ComObject) -> Vec<Grip> {
        Vec::new()
    }
}

fn owners<'a>(table: &'a mut Only, memory: &'a mut BTreeMap<u32, u8>) -> Owners<'a> {
    Owners { table, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

/// 番地 0x1000 の文章 `text` を答える渡し手の答え。
fn answered(text: &[u16]) -> Answered {
    let length = u32::try_from(text.len()).unwrap();
    Answered { result: 0, contents: vec![0x1000_u32.to_le_bytes().to_vec(), length.to_le_bytes().to_vec()] }
}

proptest! {
    #[test]
    fn arguments_are_checked_before_the_source(this in 1_u32..3, source in 0_u32..3, length in 0_u32..4, sink in 0_u32..3) {
        let (mut table, mut memory) = (Only, BTreeMap::new());
        let args = (ComObject(this), ComObject(source), Index(0), DataLength(length), ComObject(sink));
        match AnalyzeScript::start(owners(&mut table, &mut memory), args) {
            Err(_) => prop_assert_eq!(this, 2),
            Ok(Step::Done(answer)) => {
                let expected = if source == 0 || sink == 0 { E_INVALIDARG } else { S_OK };
                prop_assert!(answer == Answer::new(expected) && (source == 0 || sink == 0 || length == 0));
            }
            Ok(Step::Ask(wanted, _)) => {
                let asks_text = matches!(wanted, Wanted::Text { .. });
                prop_assert!(asks_text && length > 0);
            }
        }
    }

    #[test]
    fn the_runs_go_to_the_sink_in_order(text in prop::collection::vec(prop_oneof![Just(0x61u16), Just(0x20), Just(0x0A), Just(0x3042)], 1..12), position in 0_u32..100) {
        let (mut table, mut memory) = (Only, BTreeMap::new());
        for (offset, byte) in (0_u32..).zip(text.iter().flat_map(|unit| unit.to_le_bytes())) {
            memory.insert(0x1000_u32.saturating_add(offset), byte);
        }
        let length = u32::try_from(text.len()).unwrap();
        let args = (ComObject(1), ComObject(2), Index(position), DataLength(length), ComObject(3));
        let Ok(Step::Ask(_, mut next)) = AnalyzeScript::start(owners(&mut table, &mut memory), args) else {
            return Err(TestCaseError::fail("渡し手を呼ばない"));
        };
        let mut reply = answered(&text);
        let mut end = position;
        loop {
            match AnalyzeScript::resume(owners(&mut table, &mut memory), next, reply) {
                Ok(Step::Ask(Wanted::Script { position: at, length, .. }, scripting)) => {
                    prop_assert_eq!(at, end);
                    end = end.saturating_add(length);
                    next = scripting;
                    reply = Answered { result: 0, contents: Vec::new() };
                }
                Ok(Step::Done(answer)) => {
                    prop_assert!(answer == Answer::new(S_OK));
                    break;
                }
                other => return Err(TestCaseError::fail(format!("{other:?}"))),
            }
        }
        prop_assert_eq!(end, position.saturating_add(length));
    }
}
