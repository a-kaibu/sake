use crate::pidns::Spaces;
use proptest::prelude::*;

use super::{information, wanting, Asked, Found};
use crate::errno::Errno;
use crate::groups::Wanted;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn kinds_name_children(kind in 0_u32..6, id in any::<u32>(), options in prop_oneof![0_u32..16, any::<u32>()], held in any::<Option<u32>>()) {
        let states = options & 0xE != 0;
        let known = options & !0xE100_000F == 0;
        let negative = id.cast_signed() < 0;
        let expected = match kind {
            _ if !known || !states => Err(Errno::Invalid),
            0 => Ok(Wanted::Any),
            1 if !negative && id != 0 => Ok(Wanted::Child(id)),
            2 if id == 0 => Ok(Wanted::OwnGroup),
            2 if !negative => Ok(Wanted::Group(id)),
            3 if !negative => held.map(Wanted::Child).ok_or(Errno::BadDescriptor),
            _ => Err(Errno::Invalid),
        };
        let wanted = wanting(Asked { kind, id, options }, held, Spaces::default().view(1));
        prop_assert_eq!(wanted.map(|wanted| wanted.child), expected);
        if let Ok(wanted) = wanted {
            prop_assert_eq!(wanted.at_once, options & 1 != 0);
            prop_assert_eq!(wanted.exited, options & 4 != 0);
            prop_assert_eq!(wanted.kept, options & 0x100_0000 != 0);
        }
    }

    #[test]
    fn the_fields_follow_the_width(wide in any::<bool>(), found in any::<Option<(u32, u32, u32, u32)>>()) {
        let found = found.map(|(code, process, user, status)| Found { code, process, user, status });
        let fields = information(wide, found);
        let values = found.map_or([0; 6], |found| [17, 0, found.code, found.process, found.user, found.status]);
        prop_assert_eq!(fields.map(|(_, value)| value), values);
        let offsets = if wide { [0, 4, 8, 16, 20, 24] } else { [0, 4, 8, 12, 16, 20] };
        prop_assert_eq!(fields.map(|(at, _)| at), offsets);
    }
}
