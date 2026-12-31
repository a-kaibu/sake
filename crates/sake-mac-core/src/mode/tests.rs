use proptest::prelude::*;

use super::{Adopted, Kind, Opening, Parsed, parse};

#[test]
fn modes_become_flags() {
    for (text, flags) in [("r", 0), ("rb", 0), ("w", 0x601), ("wb", 0x601), ("wx", 0xE01), ("wbx", 0xE01), ("a", 0x209), ("ab", 0x209), ("r+", 2), ("rb+", 2), ("w+", 0x602), ("w+x", 0xE02), ("a+", 0x20A)] {
        let Parsed::Mode(mode) = parse(text.as_bytes()) else { panic!("{text}") };
        assert_eq!(mode.flags(), flags, "{text}");
        assert_eq!(mode.writes(), text.contains('+') || mode.kind != Kind::Read);
        assert_eq!(mode.reads(), text.contains('+') || mode.kind == Kind::Read);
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
            Parsed::Mode(mode) => {
                prop_assert!(!text.contains(['e', 'z']));
                prop_assert_eq!(mode.update, text.contains('+'));
                prop_assert!(mode.reads() || mode.writes());
                prop_assert_eq!(mode.reads() && mode.writes(), mode.update);
            }
            Parsed::Unmeasured => prop_assert!(matches!(first, Some(b'r' | b'w' | b'a'))),
        }
    }
}

proptest! {
    /// `fdopen` のストリームは、記述子が許す向きにだけ付く。
    #[test]
    fn a_stream_needs_the_descriptors_direction(text in "[rwa][bx+]{0,2}", reads: bool, writes: bool) {
        let Parsed::Mode(mode) = parse(text.as_bytes()) else { return Ok(()) };
        let answer = mode.adopt(Opening { reads, writes });
        if mode.update || !matches!(mode.kind, Kind::Read | Kind::Write) {
            prop_assert_eq!(answer, Adopted::Unmeasured);
        } else {
            let needed = if mode.kind == Kind::Read { reads } else { writes };
            prop_assert_eq!(answer, if needed { Adopted::Stream } else { Adopted::Invalid });
        }
    }
}
