//! 資源の名前の読み方の性質。

use sake_winapi::args::{Ansi, Wide};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_pe::Key;
use sake_winapi::guest::Va;

use super::name_at;
use crate::testing::guest_of;

/// 名前の文字列を置く番地 (番号と読まれない 64 KB の上)。
const NAMED: u32 = 0x3_0000;

proptest! {
    /// "#" と十進の数の名前は、W 版では番号、A 版では扱わない。
    #[test]
    fn only_the_wide_version_reads_a_hashed_name_as_a_number(id in any::<u16>()) {
        let text = format!("#{id}\0");
        let mut memory: BTreeMap<u32, u8> = (NAMED..).zip(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        prop_assert_eq!(name_at::<Wide>(guest_of(&mut memory), Va::new(NAMED)).ok(), Some(Key::Id(id)));
        let mut memory: BTreeMap<u32, u8> = (NAMED..).zip(text.bytes()).collect();
        prop_assert!(name_at::<Ansi>(guest_of(&mut memory), Va::new(NAMED)).is_err());
    }

    /// 番地の値が 64 KB より下なら番号。
    #[test]
    fn a_small_address_is_a_number(id in any::<u16>()) {
        let mut memory = BTreeMap::new();
        prop_assert_eq!(name_at::<Ansi>(guest_of(&mut memory), Va::new(u32::from(id))).ok(), Some(Key::Id(id)));
    }
}
