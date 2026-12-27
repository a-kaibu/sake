use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::cases::WindowscodecsCase;
use crate::testing::word;

/// 列挙の物と出力先。
const THIS: ComObject = ComObject(0x1000);
const OUT: u32 = 0x4000;

struct One;

impl Enumerations for One {
    fn is_listing(&self, at: u32) -> bool {
        at == THIS.0
    }
}

fn state(memory: &mut BTreeMap<u32, u8>) -> State<'_> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { listings: &One, guest }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 写した列挙のポインタを出力先へ書く。NULL は作らずに E_INVALIDARG。
    #[test]
    fn a_clone_writes_the_copy(address in any::<u32>(), given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT + 4).map(|at| (at, 0xcc)).collect();
        let started = CloneListing::start(state(&mut memory), (THIS, out)).unwrap();
        let answered = match started {
            Step::Done(answer) => answer.value,
            Step::Ask(asked, copied) => {
                prop_assert_eq!(asked, CopyListing { of: THIS.0 });
                let resumed = CloneListing::resume(state(&mut memory), copied, address).unwrap();
                let Step::Done(answer) = resumed else { panic!("続きが残った") };
                answer.value
            }
        };
        prop_assert_eq!(answered, if given { 0 } else { 0x8007_0057 });
        prop_assert_eq!(word(&memory, OUT), if given { address } else { 0xcccc_cccc });
        let other = CloneListing::start(state(&mut memory), (ComObject(1), out));
        prop_assert!(matches!(other, Err(Halt::Refused(case)) if case == WindowscodecsCase::NotWicObject.into()));
    }
}
