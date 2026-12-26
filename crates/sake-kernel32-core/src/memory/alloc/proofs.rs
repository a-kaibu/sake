//! `MEM_*` の値の解釈 (`alloc_kind`) と上から探す空きの先頭 (`top_of_gap`) の、全ての 32 ビットの値についての性質。

use super::{AllocKind, GRANULE, Kind, MEM_COMMIT, MEM_RESERVE, MEM_TOP_DOWN, Side, alloc_kind, top_of_gap};

/// 扱える種類は、種類と探し方から元の値へ戻る。MEM_COMMIT・MEM_RESERVE・MEM_TOP_DOWN だけの値は、確保の種類が
/// 一つも無いときに限って無効で、扱わない値にはならない。
#[kani::proof]
#[kani::unwind(1)]
fn alloc_kinds_keep_every_bit() {
    let value: u32 = kani::any();
    let known = MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN;
    match alloc_kind(value) {
        Kind::Valid(kind, side) => {
            let kinds = match kind {
                AllocKind::Reserve => MEM_RESERVE,
                AllocKind::Commit => MEM_COMMIT,
                AllocKind::ReserveCommit => MEM_COMMIT | MEM_RESERVE,
            };
            let sides = match side {
                Side::Low => 0,
                Side::High => MEM_TOP_DOWN,
            };
            assert_eq!(kinds | sides, value);
        }
        Kind::Invalid => assert!(value & !known != 0 || value & (MEM_COMMIT | MEM_RESERVE) == 0),
        Kind::Special => assert!(value & !known != 0),
    }
}

/// 答えは空きの中に収まる 64 KiB の倍数で、それより 64 KiB 高い先頭は収まらない。答えが無ければ、空きの中のどの
/// 64 KiB の倍数から始めても収まらない。
#[kani::proof]
#[kani::unwind(1)]
fn top_of_gap_is_the_highest_fit() {
    let (start, end, len): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let other: u32 = kani::any();
    let fits = |base: u32| base & (GRANULE - 1) == 0 && base >= start && u64::from(base) + u64::from(len) <= u64::from(end);
    match top_of_gap(&(start..end), len) {
        Some(base) => {
            assert!(fits(base));
            assert!(!fits(other) || other <= base);
        }
        None => assert!(!fits(other)),
    }
}
