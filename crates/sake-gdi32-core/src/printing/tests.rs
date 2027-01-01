//! 印刷の関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::dc::calls::tests::{One, lent};
use crate::dc::{Attributes, Hgdi};

const AT: u32 = 0x1000;

fn dcs() -> One {
    One(Attributes::new(Hgdi(9)))
}

fn memory(words: u32) -> BTreeMap<u32, u8> {
    (AT..AT.saturating_add(words)).map(|at| (at, 0x55)).collect()
}



proptest! {
    #[test]
    fn printing_never_starts(dc in 0..3_u32) {
        let (mut table, mut bytes) = (dcs(), memory(4));
        let started = start_doc(lent(&mut table, &mut bytes), (Hdc(dc), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(started, Ok(SP_ERROR));
        prop_assert_eq!(page(lent(&mut table, &mut bytes), (Hdc(dc),)).map(|answer| answer.value), Ok(SP_ERROR));
        prop_assert_eq!(comment(lent(&mut table, &mut bytes), (Hdc(dc), Number(0), Va::new(0))).map(|answer| answer.value), Ok(TRUE));
        let reset = reset_dc(lent(&mut table, &mut bytes), (Hdc(dc), Va::new(0))).map(|answer| answer.value);
        prop_assert_eq!(reset, Ok(0));
        let matched = color_match_to_target(lent(&mut table, &mut bytes), (Hdc(dc), Hdc(0), Number(1))).map(|answer| answer.value);
        prop_assert_eq!(matched, Ok(FALSE));
    }

    #[test]
    fn only_listed_escapes_are_supported(code in prop_oneof![Just(0x100_u32), Just(0xC01), any::<u32>()]) {
        let (mut table, mut bytes) = (dcs(), memory(4));
        for (at, byte) in (AT..).zip(code.to_le_bytes()) {
            bytes.insert(at, byte);
        }
        let got = escape(lent(&mut table, &mut bytes), (Hdc(1), Number(QUERY), Number(4), Va::new(AT), Va::new(0))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(u32::from(code == 0x100 || code == 0xC01)));
    }

    #[test]
    fn an_escape_output_is_cleared(length in 0..16_u32) {
        let (mut table, mut bytes) = (dcs(), memory(16));
        let got = ext_escape(lent(&mut table, &mut bytes), (Hdc(1), Number(9999), Number(0), Va::new(0), Number(length), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(0));
        let cleared = bytes.values().filter(|&&byte| byte == 0).count();
        prop_assert_eq!(u32::try_from(cleared), Ok(length));
    }

    #[test]
    fn only_the_same_ramp_is_taken(at in 0..1536_usize, changed in any::<u8>()) {
        let mut table = dcs();
        let mut ramp = gamma_ramp();
        if let Some(byte) = ramp.get_mut(at) {
            *byte = changed;
        }
        let same = ramp.as_slice() == gamma_ramp().as_slice();
        let mut bytes: BTreeMap<u32, u8> = (AT..).zip(ramp).collect();
        let got = set_device_gamma_ramp(lent(&mut table, &mut bytes), (Hdc(1), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(got.is_ok(), same);
    }
}
