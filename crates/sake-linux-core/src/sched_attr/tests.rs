use proptest::prelude::*;

use super::{Attributes, Declined, FIRST_SIZE, LARGEST_SIZE, Reading, SIZE, declared, reading, reported};
use crate::errno::Errno;
use crate::ioprio::IoPriority;
use crate::priority::{Holder, Niceness};

fn holder(user: u32, nice: i32) -> Holder {
    Holder { process: 7, group: 7, user, niceness: Niceness::clamped(nice), io: IoPriority::default() }
}

fn bytes(policy: u32, flags: u64, nice: i32, priority: u32) -> Vec<u8> {
    let mut bytes = Vec::from(56_u32.to_le_bytes());
    bytes.extend(policy.to_le_bytes());
    bytes.extend(flags.to_le_bytes());
    bytes.extend(nice.to_le_bytes());
    bytes.extend(priority.to_le_bytes());
    bytes.resize(SIZE, 0);
    bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn lengths_are_bounded(length in any::<u32>(), process in any::<u32>(), at: u64, flags in 0_u32..3) {
        let size = usize::try_from(length).unwrap();
        let fits = (FIRST_SIZE..=LARGEST_SIZE).contains(&size);
        match reading(Reading { process, at, length, flags }) {
            Ok(written) => {
                prop_assert!(fits && at != 0 && flags == 0 && process < 0x8000_0000);
                prop_assert_eq!(written, size.min(SIZE));
            }
            Err(errno) => {
                prop_assert_eq!(errno, Errno::Invalid);
                prop_assert!(!fits || at == 0 || flags != 0 || process >= 0x8000_0000);
            }
        }
        let expected = match length {
            0 => Ok(FIRST_SIZE),
            _ if fits => Ok(size),
            _ => Err(Errno::ArgumentsTooLong),
        };
        prop_assert_eq!(declared(length), expected);
    }

    #[test]
    fn what_is_read_is_accepted_again(nice in -20_i32..20, length in FIRST_SIZE..=SIZE) {
        let niceness = Niceness::clamped(nice);
        let read = reported(niceness, length);
        let again = Attributes::parsed(read.get(..length).unwrap()).unwrap();
        prop_assert_eq!(again.niceness(1000, &holder(1000, nice)), Ok(niceness));
        prop_assert_eq!(usize::from(read[0]), length);
        prop_assert_eq!(&read[52..], &1024_u32.to_le_bytes());
    }

    #[test]
    fn unknown_tails_are_refused(tail in prop::collection::vec(0_u8..2, 0..16), nice: i32, policy: u32) {
        let mut given = bytes(policy, 0, nice, 0);
        given.extend(&tail);
        match Attributes::parsed(&given) {
            Ok(found) => {
                prop_assert!(tail.iter().all(|byte| *byte == 0) && policy < 0x8000_0000);
                if policy == 0 {
                    prop_assert_eq!(found.niceness(0, &holder(5, 0)), Ok(Niceness::clamped(nice)));
                }
            }
            Err(Errno::ArgumentsTooLong) => prop_assert!(tail.iter().any(|byte| *byte != 0)),
            Err(errno) => {
                prop_assert_eq!(errno, Errno::Invalid);
                prop_assert!(policy >= 0x8000_0000);
            }
        }
    }

    #[test]
    fn only_allowed_changes_are_made(
        policy in 0_u32..9, flags in prop::sample::select(vec![0_u64, 1, 8, 0x80, 0x100]), priority in 0_u32..101,
        nice in -20_i32..20, held in -20_i32..20, user in 0_u32..3, owner in 0_u32..3,
    ) {
        let found = Attributes::parsed(&bytes(policy, flags, nice, priority)).unwrap().niceness(user, &holder(owner, held));
        match found {
            Ok(niceness) => {
                prop_assert!(policy == 0 && flags == 0 && priority == 0);
                prop_assert!(user == 0 || (user == owner && nice >= held));
                prop_assert_eq!(niceness, Niceness::clamped(nice));
            }
            Err(Declined::Error(Errno::NotPermitted)) => prop_assert!(user != 0 && (user != owner || nice < held)),
            Err(Declined::Error(errno)) => prop_assert_eq!(errno, Errno::Invalid),
            Err(Declined::Unhandled) => prop_assert!(flags != 0 || [1, 2, 3, 5].contains(&policy)),
        }
    }
}
