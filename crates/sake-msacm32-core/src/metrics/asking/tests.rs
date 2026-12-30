//! acmMetrics の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, InfoClass};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation as _, Step};

use super::Metrics;
use crate::answers::{INVALHANDLE, INVALPARAM};
use crate::driven::View;
use crate::state::handles::Handles;

/// 数を書く番地。
const OUT: u32 = 0x1000;

proptest! {
    #[test]
    fn prop_the_metrics_answer_for_any_handle(object in prop_oneof![Just(0_u32), 0_u32..0x40, any::<u32>()], metric in 0_u32..110, out in prop_oneof![Just(0_u32), Just(OUT)]) {
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(4)).map(|address| (address, 0)).collect();
        let mut handles = Handles::default();
        let mut step = Metrics::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, (AcmHandle(object), InfoClass(metric), Va::new(out))).unwrap();
        let answer = loop {
            match step {
                Step::Done(answer) => break answer,
                Step::Ask(_, next) => step = Metrics::resume(View { guest: Guest::sole(&mut memory), handles: &mut handles }, next, 0).unwrap(),
            }
        };
        if object != 0 && handles.subject(object).is_none() {
            prop_assert_eq!(answer.value, INVALHANDLE);
        } else if out == 0 {
            prop_assert_eq!(answer.value, INVALPARAM);
        }
    }
}
