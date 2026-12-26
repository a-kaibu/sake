//! クリティカルセクションの計算の性質。

use proptest::prelude::*;

use super::{DEFAULT_SPIN, ExInit, Request, Placed, Pool, RECORDS, Slot, SpinChange, Waiting, contended_spin, ex_request, given_spin, set_spin, unwaited, waiters};

proptest! {
    /// 回る回数は下の 24 ビットだけを使い、0 なら既定の値。待つと動的な回数は 100 まで一つずつ減る。
    #[test]
    fn a_spin_count_keeps_its_marks(spin in any::<u32>(), old in any::<u32>()) {
        let given = given_spin(spin);
        prop_assert_eq!(given, if spin.trailing_zeros() >= 24 { DEFAULT_SPIN } else { spin & 0x00FF_FFFF });
        let set = set_spin(SpinChange { old, value: spin });
        prop_assert_eq!((set.field & 0xFF00_0000, set.field & 0x00FF_FFFF), (old & 0xFF00_0000, spin & 0x00FF_FFFF));
        prop_assert_eq!(set.returned, old & 0x00FF_FFFF);
        let next = contended_spin(old);
        prop_assert!(next == old || next.checked_add(1) == Some(old));
        prop_assert_eq!(next & 0xFF00_0000, old & 0xFF00_0000);
    }

    /// 回る回数の上の 8 ビットか旗の上の 3 ビットがあれば断り、断らなければ Fields の印は旗から来る。
    #[test]
    fn extended_initialization_refuses_high_bits(spin in any::<u32>(), flags in any::<u32>()) {
        let answer = ex_request(Request { spin, flags });
        if spin > 0x00FF_FFFF || flags >= 0x2000_0000 {
            prop_assert_eq!(answer, ExInit::Invalid);
        } else if let ExInit::Fields(count) = answer {
            prop_assert_eq!(count & 0x0900_0000, flags & 0x0900_0000);
        }
    }

    /// 待つスレッドの数は LockCount の下の 2 ビットによらず、終わったスレッドより多ければ手放さない。
    #[test]
    fn abandoned_waiters_do_not_count(count in 0_u32..1 << 30, low in 0_u32..4, abandoned in any::<u32>()) {
        let lock_count = !(count << 2) & !3 | low;
        prop_assert_eq!(waiters(lock_count), count);
        prop_assert_eq!(unwaited(Waiting { lock_count, abandoned }), count <= abandoned);
    }

    /// 記録のアドレスと番号は互いに決まり、置き場の中に収まる。
    #[test]
    fn a_record_and_its_slot_name_each_other(pool in any::<u32>(), slot in 0_u32..2 * RECORDS, wide in any::<bool>()) {
        let shape = if wide { Pool { links: 16, record_len: 48 } } else { Pool { links: 8, record_len: 32 } };
        if let Some(address) = shape.record_at(Slot { pool, slot }) {
            prop_assert!(slot < RECORDS);
            prop_assert_eq!(shape.slot_of(Placed { pool, address }), Some(slot));
            prop_assert!(u64::from(address).saturating_add(shape.record_len.into()) <= u64::from(pool).saturating_add(shape.bytes().into()));
        }
    }
}
