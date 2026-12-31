use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable as _, PropVariantAt};
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;

use super::{PropVariantClear, owned};

const VALUE: u32 = 0x100;

proptest! {
    /// 持つブロックがあれば返してから、無ければすぐに 16 バイトを 0 にする。返せないブロックは拒み、知らない型は何も変えない。
    #[test]
    fn clearing_releases_what_the_type_owns(kind in prop_oneof![0..80_u16, any::<u16>()], low in 1_u32.., high in 1_u32.., freed in any::<bool>()) {
        let mut bytes = [0x55; 16];
        for (byte, value) in bytes.iter_mut().zip(kind.to_le_bytes()) {
            *byte = value;
        }
        for (byte, value) in bytes.iter_mut().skip(8).zip(low.to_le_bytes().into_iter().chain(high.to_le_bytes())) {
            *byte = value;
        }
        let mut memory: BTreeMap<u32, u8> = (VALUE..).zip(bytes).collect();
        let mut step = PropVariantClear::start(Guest::sole(&mut memory), (PropVariantAt::narrow(Va::new(VALUE)),));
        let block = owned(kind, low, high);
        if let Some(block) = block.filter(|&block| block != 0) {
            let Ok(Step::Ask(asked, next)) = step else { panic!("返すのを頼まない") };
            prop_assert_eq!(asked.block, block);
            step = PropVariantClear::resume(Guest::sole(&mut memory), next, freed);
        }
        let now = Guest::sole(&mut memory).read::<16>(Va::new(VALUE)).unwrap();
        if block.is_none() || (block != Some(0) && !freed) {
            prop_assert!(matches!(step, Err(Halt::Refused(_))));
            prop_assert_eq!(now, bytes);
        } else {
            prop_assert_eq!(step, Ok(Step::Done(Answer::new(0))));
            prop_assert_eq!(now, [0; 16]);
        }
    }

    /// 64 ビットは 24 バイトを消し、番地を持つ型の欄が 4 GB 以上なら何も変えずに拒む。
    #[test]
    fn a_wide_value_is_cleared_whole(kind in prop_oneof![Just(3_u16), Just(31), Just(65)], field in 1_u64..) {
        let mut bytes = [0x55; 24];
        for (byte, value) in bytes.iter_mut().zip(kind.to_le_bytes()) {
            *byte = value;
        }
        for (byte, value) in bytes.iter_mut().skip(8).zip(field.to_le_bytes().into_iter().chain(field.to_le_bytes())) {
            *byte = value;
        }
        let mut memory: BTreeMap<u32, u8> = (VALUE..).zip(bytes).collect();
        let value = PropVariantAt::from_slot(u64::from(VALUE), Word::Wide).unwrap();
        let mut step = PropVariantClear::start(Guest::sole(&mut memory), (value,));
        if let Ok(Step::Ask(_, next)) = step {
            step = PropVariantClear::resume(Guest::sole(&mut memory), next, true);
        }
        let now = Guest::sole(&mut memory).read::<24>(Va::new(VALUE)).unwrap();
        if kind != 3 && u32::try_from(field).is_err() {
            prop_assert!(matches!(step, Err(Halt::Refused(_))));
            prop_assert_eq!(now, bytes);
        } else {
            prop_assert_eq!(step, Ok(Step::Done(Answer::new(0))));
            prop_assert_eq!(now, [0; 24]);
        }
    }
}
