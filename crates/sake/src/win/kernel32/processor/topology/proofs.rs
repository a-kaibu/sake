//! CPU の並びの項目 (`entry`・`laid`) の性質。Windows 実機との照合は guest/machinfo.c の縦断試験。

use super::{ENTRIES, PROCESSORS, Relation, entry, laid};

/// 最初の項目はコアで、コアのマスクは重ならずに全ての CPU を覆う。どの項目のマスクも空でなく、CPU の外を含まない。
/// 使わない欄は 0。
#[kani::proof]
#[kani::unwind(20)]
fn logical_processor_entries() {
    assert!(matches!(entry(0), (_, Relation::Core)));
    let mut cores = 0;
    for at in 0..ENTRIES {
        let (mask, relation) = entry(at);
        assert!(mask != 0 && mask & !PROCESSORS == 0);
        if matches!(relation, Relation::Core) {
            assert!(cores & mask == 0 && mask.count_ones() == 1);
            cores |= mask;
        }
    }
    assert_eq!(cores, PROCESSORS);
    let at: usize = kani::any_where(|at| *at < ENTRIES);
    let (mask, relation) = entry(at);
    let bytes = laid((mask, relation));
    assert_eq!(bytes[..4], mask.to_le_bytes());
    assert!(bytes[5..8] == [0; 3] && bytes[17..] == [0; 7]);
    match relation {
        Relation::Core => assert!(bytes[4] == 0 && bytes[8..17] == [0; 9]),
        Relation::Node => assert!(bytes[4] == 1 && bytes[8..17] == [0; 9]),
        Relation::Cache { level, ways, size, holds: _ } => assert!(bytes[4] == 2 && bytes[8] == level && bytes[9] == ways && bytes[10..12] == [64, 0] && bytes[12..16] == size.to_le_bytes()),
        Relation::Package => assert!(bytes[4] == 3 && bytes[8..17] == [0; 9]),
    }
}
