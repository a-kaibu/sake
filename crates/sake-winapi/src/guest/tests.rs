//! ゲストのメモリの長い読み出しを、番地を一つずつ読んだものと比べる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Access, CHUNK_LEN, Guest, Va};
use crate::step::Halt;

/// 番地の下の桁を中身にしたバイト。
const fn content(at: u32) -> u8 {
    at.to_le_bytes()[0] ^ at.to_le_bytes()[2]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// 一度に読む大きさをまたいでも、続いた番地のバイトを読み、無い番地があれば始めの所で止まる。
    #[test]
    fn a_long_read_is_the_bytes_in_order(chunks in 0_u32..3, around in 0_u32..5, base in 0_u32..9, hole in prop::option::of(0_u32..3 * CHUNK_LEN)) {
        let len = chunks.saturating_mul(CHUNK_LEN).saturating_add(around);
        let end = base.saturating_add(len);
        let gap = hole.map(|at| base.saturating_add(at)).filter(|at| *at < end);
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        for at in (base..end).filter(|at| Some(*at) != gap) {
            memory.insert(at, content(at));
        }
        let mut guest = Guest::sole(&mut memory);
        let read = guest.read_vec(Va::new(base), usize::try_from(len).map_err(|_| TestCaseError::fail("長さ"))?);
        match (read, gap) {
            (Ok(bytes), None) => prop_assert_eq!(bytes, (base..end).map(content).collect::<Vec<u8>>()),
            (Err(Halt::Fault(fault)), Some(gap)) => prop_assert!(fault.addr == gap && fault.access == Access::Read),
            (other, gap) => prop_assert!(false, "{:?} {:?}", other, gap),
        }
    }
}
