use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation as _, Step};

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
        let mut step = PropVariantClear::start(Guest::sole(&mut memory), (Va::new(VALUE),));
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
}
