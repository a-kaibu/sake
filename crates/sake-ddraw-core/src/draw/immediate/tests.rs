use proptest::prelude::*;
use sake_winapi::args::{Flags, Number, ValueType};

use super::{begin, index};
use crate::borrow::bench::{THIS, memory, run, table};
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::devices::Edition;
use crate::held::Early;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_a_group_collects_indices_only_when_indexed(kind: u32, value: u32) {
        let mut device = crate::create::device::made_on(0);
            device.early = Some(Early { edition: Edition::Third, ..crate::device7::tests::early() });
        let mut table = table(Kind::Device7(Box::new(device)));
        let mut memory = memory();
        let outside = run(&mut table, &mut memory, |state| index(state, (THIS, Number(value))));
        prop_assert_eq!(outside.ok().map(|answer| answer.value), Some(E_INVALIDARG));
        let begun = run(&mut table, &mut memory, |state| begin(state, (THIS, ValueType(kind), Flags(0x1c4), Flags(0))));
        prop_assert_eq!(begun.ok().map(|answer| answer.value), Some(DD_OK));
        prop_assert!(run(&mut table, &mut memory, |state| index(state, (THIS, Number(value)))).is_err());
    }
}
