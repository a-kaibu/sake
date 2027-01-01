use proptest::prelude::*;

use super::{Named, Query, Request, Source, request};

proptest! {
    #[test]
    fn prop_only_the_measured_requests_are_taken(use_attributes in any::<bool>(), display in any::<bool>(), kind in any::<bool>(), attributes in prop_oneof![Just(0u32), Just(0x10), Just(0x80), any::<u32>()], other in 0u32..15) {
        let flags = [(use_attributes, 0x10u32), (display, 0x200), (kind, 0x400)].iter().filter(|(on, _)| *on).fold(0u32, |all, (_, flag)| all | flag);
        let taken = request(Query { attributes, flags, empty: false });
        let known = [0, 0x10, 0x80].contains(&attributes);
        let expected = if !display && !kind {
            known.then_some(Request::Blank)
        } else if use_attributes {
            known.then_some(Request::Named(Named { source: Source::Attributes(attributes == 0x10), display, kind }))
        } else {
            Some(Request::Named(Named { source: Source::File, display, kind }))
        };
        prop_assert_eq!(taken, expected);
        let unmeasured = [0x100u32, 0x4000, 0x8000, 0x2_0000, 0x1, 0x2, 0x4, 0x8, 0x20, 0x40, 0x80, 0x1_0000, 0x4_0000, 0x8_0000, 0x10_0000];
        let with = flags | unmeasured[usize::try_from(other).unwrap()];
        prop_assert_eq!(request(Query { attributes, flags: with, empty: false }), None);
    }

    #[test]
    fn prop_the_program_type_is_asked_alone_or_beside_the_names(attributes in prop_oneof![Just(0u32), Just(0x10), Just(0x80), any::<u32>()]) {
        let asked = |flags| request(Query { attributes, flags, empty: false });
        prop_assert_eq!(asked(0x2000), (attributes == 0).then_some(Request::ExeType));
        prop_assert_eq!(asked(0x2010), (attributes == 0x80).then_some(Request::Blank));
        let named = Request::Named(Named { source: Source::File, display: true, kind: true });
        prop_assert_eq!(asked(0x2600), (attributes == 0).then_some(named));
    }
}
