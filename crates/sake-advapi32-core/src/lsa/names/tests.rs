//! LSA の名前を引く答えの性質。

use proptest::prelude::*;

use super::{INVALID_SERVER_STATE, NO_SUCH_PRIVILEGE, Name, Pointers, privilege_name};
use crate::lsa::Access;
use crate::privilege::{NAMES, number};

proptest! {
    /// 名前引きの権利があるときだけ、番号の特権の名前が引ける。
    #[test]
    fn a_privilege_is_named_only_with_the_lookup_right(access in any::<u32>(), luid in prop_oneof![0..48_u64, any::<u64>()]) {
        match privilege_name(Access(access), luid) {
            Ok(name) => {
                prop_assert!(access & 0x800 != 0);
                let units: Vec<u16> = name.encode_utf16().collect();
                prop_assert_eq!(number(&units).map(u64::from), Some(luid));
            }
            Err(INVALID_SERVER_STATE) => prop_assert!(access & 0x800 == 0),
            Err(status) => {
                prop_assert_eq!(status, NO_SUCH_PRIVILEGE);
                prop_assert!(access & 0x800 != 0 && !(2..=36).contains(&luid));
            }
        }
    }

    /// ブロックの番地の先の、長さの分の文字が名前で、直後に 0 がある。
    #[test]
    fn the_block_reads_back_as_the_name(at in 0..0xFFFF_0000_u32, chosen in 0..NAMES.len(), wide: bool) {
        let pointers = if wide { Pointers::Wide } else { Pointers::Narrow };
        let name = Name(NAMES[chosen]);
        let block = name.block(at, pointers).unwrap();
        prop_assert_eq!(Some(block.len()), name.block_size(pointers).map(|size| usize::try_from(size).unwrap()));
        let length = usize::from(u16::from_le_bytes([block[0], block[1]]));
        prop_assert_eq!(usize::from(u16::from_le_bytes([block[2], block[3]])), length.checked_add(2).unwrap());
        let header: u8 = if wide { 16 } else { 8 };
        let pointer = if wide { u64::from_le_bytes(block[8..16].try_into().unwrap()) } else { u64::from(u32::from_le_bytes(block[4..8].try_into().unwrap())) };
        prop_assert_eq!(pointer, u64::from(at).checked_add(u64::from(header)).unwrap());
        let half = length.checked_div(2).unwrap();
        let units: Vec<u16> = block[usize::from(header)..].chunks(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        prop_assert_eq!(&units[..half], &NAMES[chosen].encode_utf16().collect::<Vec<_>>()[..]);
        prop_assert_eq!(&units[half..], &[0]);
    }
}
