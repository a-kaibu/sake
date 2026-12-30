//! 装置の能力を尋ねる方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, DxgiFormat, Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::*;
use crate::object::testing::{OUT, THIS, a_device, memory, table, words, described};

proptest! {
    #[test]
    fn a_format_tells_its_uses(format in 0u32..200) {
        let objects = table(a_device());
        for call in [check_format_support, check_format_support10] {
            let mut memory = memory(0);
            let answer = call(described(&objects, &mut memory), (ComObject(THIS), DxgiFormat(format), Va::new(OUT))).expect("装置");
            let uses = words(&memory).first().copied();
            prop_assert_eq!(uses.map(|uses| uses == 0), Some(answer.value == 0x8000_4005));
        }
    }

    #[test]
    fn one_sample_has_one_level(format in 0u32..200) {
        let objects = table(a_device());
        let mut first = memory(0);
        let eleven = check_multisample_quality_levels(described(&objects, &mut first), (ComObject(THIS), DxgiFormat(format), DataLength(1), Va::new(OUT))).expect("装置");
        let mut second = memory(0);
        let flagged = check_multisample_quality_levels1(described(&objects, &mut second), (ComObject(THIS), DxgiFormat(format), DataLength(1), Flags(0), Va::new(OUT))).expect("装置");
        prop_assert_eq!(eleven, flagged);
        let mut third = memory(0);
        let ten = check_multisample_quality_levels10(described(&objects, &mut third), (ComObject(THIS), DxgiFormat(format), DataLength(1), Va::new(OUT))).expect("装置");
        if after_ten(format) {
            prop_assert_eq!(ten, Answer::new(0x8007_0057));
        } else {
            prop_assert_eq!(ten, eleven);
            prop_assert_eq!(words(&third), words(&first));
        }
    }

    #[test]
    fn a_format_support_feature_matches_the_format_uses(format in 0u32..100) {
        let objects = table(a_device());
        let mut memory = memory(0);
        for (at, byte) in (OUT..).zip(format.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let asked = check_feature_support(described(&objects, &mut memory), (ComObject(THIS), ValueType(FORMAT_SUPPORT), Va::new(OUT), DataLength(8)));
        prop_assert_eq!(asked, Ok(Answer::new(0)));
        prop_assert_eq!(words(&memory), vec![format, support(format)]);
    }
}
