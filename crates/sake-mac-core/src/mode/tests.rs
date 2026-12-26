use proptest::prelude::*;

use super::{Mode, Parsed, parse};

#[test]
fn modes_become_flags() {
    for (text, flags) in [("r", 0), ("rb", 0), ("w", 0x601), ("wb", 0x601), ("wx", 0xE01), ("wbx", 0xE01), ("a", 0x209), ("ab", 0x209)] {
        let Parsed::Mode(mode) = parse(text.as_bytes()) else { panic!("{text}") };
        assert_eq!(mode.flags(), flags, "{text}");
        assert_eq!(mode.writes(), mode != Mode::Read);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 開けるのは、確かめた形の文字だけ。
    #[test]
    fn only_measured_modes_open(text in "[rwabx+ez]{0,4}") {
        let first = text.bytes().next();
        match parse(text.as_bytes()) {
            Parsed::Invalid => prop_assert!(!matches!(first, Some(b'r' | b'w' | b'a'))),
            Parsed::Mode(_) => prop_assert!(!text.contains(['+', 'e', 'z'])),
            Parsed::Unmeasured => prop_assert!(matches!(first, Some(b'r' | b'w' | b'a'))),
        }
    }
}
