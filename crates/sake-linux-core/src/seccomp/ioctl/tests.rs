use proptest::prelude::*;

use super::{notice, Adding, Command};
use crate::errno::Errno;
use crate::seccomp::Data;

fn request(id: u64, words: [u32; 4], extra: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_le_bytes().to_vec();
    bytes.extend(words.into_iter().flat_map(u32::to_le_bytes));
    bytes.extend_from_slice(extra);
    bytes
}

proptest! {
    #[test]
    fn commands_are_recognised(size in 0u32..0x4000, other: u32) {
        prop_assert_eq!(Command::classified(0xc050_2100), Some(Command::Receive));
        prop_assert_eq!(Command::classified(0xc018_2101), Some(Command::Send));
        prop_assert_eq!(Command::classified(0x4008_2102), Some(Command::Valid));
        prop_assert_eq!(Command::classified(0x8008_2102), Some(Command::Valid));
        prop_assert_eq!(Command::classified(0x4008_2104), Some(Command::SetFlags));
        prop_assert_eq!(Command::classified(0x4000_2103 | size << 16), usize::try_from(size).ok().map(|size| Command::Add { size }));
        if !matches!(other, 0xc050_2100 | 0xc018_2101 | 0x4008_2102 | 0x8008_2102 | 0x4008_2104) && other & 0xffff != 0x2103 {
            prop_assert_eq!(Command::classified(other), None);
        }
    }

    #[test]
    fn additions_are_parsed(id: u64, flags in 0u32..8, source: u32, number in prop_oneof![Just(0u32), any::<u32>()], number_flags in prop_oneof![Just(0u32), Just(0o200_0000), any::<u32>()], extra in proptest::collection::vec(prop_oneof![Just(0u8), any::<u8>()], 0..4), size in 0usize..5000) {
        prop_assert_eq!(Adding::sized(size), if (24..4096).contains(&size) { Ok(()) } else { Err(Errno::Invalid) });
        let expected = if extra.iter().any(|byte| *byte != 0) {
            Err(Errno::ArgumentsTooLong)
        } else if number_flags & !0o200_0000 != 0 || flags > 3 || (number != 0 && flags & 1 == 0) {
            Err(Errno::Invalid)
        } else {
            Ok(Adding { id, source, at: (flags & 1 != 0).then_some(number), close_on_exec: number_flags != 0, replies: flags & 2 != 0 })
        };
        prop_assert_eq!(Adding::parsed(&request(id, [flags, source, number, number_flags], &extra)), expected);
    }

    #[test]
    fn notices_are_laid_out(id: u64, thread: u32, number: u32, architecture: u32, pointer: u64, arguments: [u64; 6]) {
        let bytes = notice(id, thread, &Data { number, architecture, pointer, arguments });
        prop_assert_eq!(&bytes[..8], &id.to_le_bytes());
        prop_assert_eq!(&bytes[8..12], &thread.to_le_bytes());
        prop_assert_eq!(&bytes[12..16], &[0, 0, 0, 0]);
        prop_assert_eq!(&bytes[16..20], &number.to_le_bytes());
        prop_assert_eq!(&bytes[20..24], &architecture.to_le_bytes());
        prop_assert_eq!(&bytes[24..32], &pointer.to_le_bytes());
        prop_assert_eq!(&bytes[32..40], &arguments[0].to_le_bytes());
        prop_assert_eq!(&bytes[72..], &arguments[5].to_le_bytes());
    }
}
