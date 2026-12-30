//! 列挙の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Param};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation as _, Step};

use super::Enum;
use crate::answers::NOERROR;
use crate::builtin::every;
use crate::driven::View;
use crate::state::handles::Handles;
use crate::visit::Visit;

proptest! {
    #[test]
    fn prop_the_enumeration_calls_every_listed_driver_once(instance in any::<u32>(), stop in 0_usize..10) {
        let mut memory = BTreeMap::new();
        let mut handles = Handles::default();
        let mut step = Enum::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, (Va::new(0x40_1000), Param(instance), Flags(0))).unwrap();
        let (mut calls, mut reply) = (0_usize, 0_u32);
        let answer = loop {
            match step {
                Step::Done(answer) => break answer,
                Step::Ask(ask, next) => {
                    if let Visit::Call { args, .. } = ask {
                        prop_assert_eq!(args.get(1).copied(), Some(instance));
                        reply = u32::from(calls != stop);
                        calls = calls.saturating_add(1);
                    }
                    step = Enum::resume(View { guest: Guest::sole(&mut memory), handles: &mut handles }, next, reply).unwrap();
                }
            }
        };
        prop_assert_eq!(answer.value, NOERROR);
        prop_assert_eq!(calls, every().len().min(stop.saturating_add(1)));
    }
}
