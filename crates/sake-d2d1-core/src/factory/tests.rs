use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::args::ValueType;
use sake_winapi::guest::Guest;
use sake_winapi::portable::{Portable as _, WordOut};
use sake_winapi::step::{Operation as _, Step};
use sake_winapi::word::Word;

use super::{CreateFactory, E_INVALIDARG, Factories, NewFactory};

/// IID と度合いと出力先の番地。
const IID: u32 = 0x1000;
const LEVEL: u32 = 0x2000;
const OUT: u32 = 0x3000;

/// ID2D1Factory の IID。
const FACTORY: [u8; 16] = [0x47, 0x22, 0x15, 0x06, 0x50, 0x6F, 0x5A, 0x46, 0x92, 0x45, 0x11, 0x8B, 0xFD, 0x3B, 0x60, 0x07];

fn state<'a>(memory: &'a mut BTreeMap<u32, u8>, refused: &'a mut bool) -> Factories<'a> {
    Factories { refused, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

fn memory(level: u32) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (base, bytes) in [(IID, FACTORY.to_vec()), (LEVEL, level.to_le_bytes().to_vec()), (OUT, vec![0xCC; 8])] {
        for (at, byte) in (base..).zip(bytes) {
            memory.insert(at, byte);
        }
    }
    memory
}

fn written(memory: &BTreeMap<u32, u8>) -> Vec<u8> {
    (OUT..OUT + 8).map(|at| memory.get(&at).copied().unwrap_or_default()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 知らない種類と度合いは E_INVALIDARG で、呼んだプログラムの幅の NULL を書き、失敗を覚える。知っている組は工場を頼み、済んだら
    /// その番地をプログラムの幅で書く。
    #[test]
    fn a_factory_is_asked_only_for_known_arguments(kind in prop_oneof![0_u32..4, any::<u32>()], level in prop_oneof![0_u32..5, any::<u32>()], wide: bool, address in any::<u32>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let size = if wide { 8 } else { 4 };
        let out = WordOut::from_slot(u64::from(OUT), width).map_err(|_| TestCaseError::fail("番地"))?;
        let mut memory = memory(level);
        let mut refused = false;
        let step = CreateFactory::start(state(&mut memory, &mut refused), (ValueType(kind), Va::new(IID), Va::new(LEVEL), out));
        let known = kind < 2 && level < 4;
        match step {
            Ok(Step::Done(answer)) => {
                prop_assert!(!known);
                prop_assert!(refused);
                prop_assert_eq!(answer.value, E_INVALIDARG);
                prop_assert_eq!(&written(&memory)[..size], &vec![0_u8; size][..]);
            }
            Ok(Step::Ask(NewFactory { iid }, made)) => {
                prop_assert!(known);
                prop_assert_eq!(iid, FACTORY);
                let done = CreateFactory::resume(state(&mut memory, &mut refused), made, address);
                prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer.value == 0));
                prop_assert_eq!(&written(&memory)[..size], &u64::from(address).to_le_bytes()[..size]);
                prop_assert_eq!(&written(&memory)[size..], &[0xCC_u8; 8][size..]);
            }
            Err(halt) => return Err(TestCaseError::fail(format!("{halt:?}"))),
        }
    }
}
