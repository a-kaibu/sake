use sake_geom::Span;
use sake_ordered::BTreeMap;

use proptest::prelude::*;

use super::{block_of, byte_room, write};
use crate::guest::{Guest, Va};

proptest! {
    /// 書いた BSTR は、前の語が長さで、後が 0、番地から元のブロックに戻れる。中身が無ければ中身は変えない。
    #[test]
    fn a_written_bstr_reads_back(contents in prop::collection::vec(any::<u8>(), 0..32), given in any::<bool>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x180).map(|at| (at, 0xCC)).collect();
        let bytes = u32::try_from(contents.len()).unwrap();
        let string = write(&mut Guest::sole(&mut memory), Span { start: 0x100, len: bytes }, given.then_some(contents.as_slice())).unwrap();
        prop_assert_eq!(block_of(string), Some(0x100));
        let mut guest = Guest::sole(&mut memory);
        prop_assert_eq!(u32::from_le_bytes(guest.read::<4>(Va::new(0x100)).unwrap()), bytes);
        let expected = if given { contents.clone() } else { vec![0xCC; contents.len()] };
        prop_assert_eq!(guest.read_vec(Va::new(string), contents.len()).unwrap(), expected);
        prop_assert_eq!(guest.read::<2>(Va::new(string.wrapping_add(bytes))).unwrap(), [0; 2]);
        prop_assert_eq!(byte_room(bytes), bytes.checked_add(super::EXTRA));
    }
}
