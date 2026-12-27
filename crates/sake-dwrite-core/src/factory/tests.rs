use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ValueType;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable as _, WordOut};
use sake_winapi::step::{Operation as _, Step};
use sake_winapi::word::Word;

use super::{CreateFactory, Factories, Wanted};

/// IID と出力先の番地。
const IID: u32 = 0x1000;
const OUT: u32 = 0x3000;

fn state(memory: &mut BTreeMap<u32, u8>) -> Factories<'_> {
    Factories { guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

fn memory(iid: [u8; 16]) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (base, bytes) in [(IID, iid.to_vec()), (OUT, vec![0xCC; 8])] {
        for (at, byte) in (base..).zip(bytes) {
            memory.insert(at, byte);
        }
    }
    memory
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 出力先はプログラムの幅の NULL になってから、知っている種類は IID を添えて工場を頼む。工場が作れれば、その番地をプログラムの幅で書く。
    #[test]
    fn the_factory_is_written_in_the_width_of_the_program(kind in prop_oneof![0_u32..4, any::<u32>()], iid: [u8; 16], wide: bool, reply in any::<Result<u32, u32>>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let size: usize = if wide { 8 } else { 4 };
        let out = WordOut::from_slot(u64::from(OUT), width).map_err(|_| TestCaseError::fail("番地"))?;
        let mut memory = memory(iid);
        let step = CreateFactory::start(state(&mut memory), (ValueType(kind), Va::new(IID), out));
        prop_assert_eq!(&memory.range(OUT..OUT + 8).map(|(_, byte)| *byte).collect::<Vec<u8>>()[..size], &[0_u8; 8][..size]);
        let Ok(Step::Ask(wanted, made)) = step else { return Err(TestCaseError::fail("頼まなかった")) };
        let expected = if kind < 2 { Wanted::Factory { iid, isolated: kind == 1 } } else { Wanted::Unknown };
        prop_assert_eq!(wanted, expected);
        let Ok(Step::Done(answer)) = CreateFactory::resume(state(&mut memory), made, reply) else { return Err(TestCaseError::fail("終わらなかった")) };
        prop_assert_eq!(answer.value, reply.err().unwrap_or(0));
        prop_assert_eq!(&memory.range(OUT..OUT + 8).map(|(_, byte)| *byte).collect::<Vec<u8>>()[..size], &u64::from(reply.ok().unwrap_or(0)).to_le_bytes()[..size]);
        prop_assert_eq!(&memory.range(OUT..OUT + 8).map(|(_, byte)| *byte).collect::<Vec<u8>>()[size..], &[0xCC_u8; 8][size..]);
    }
}
