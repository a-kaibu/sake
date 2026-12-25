//! FLS の番号の読み方と次の番号の性質。

use super::{Index, LIMIT, Named};

/// 範囲: Index::named の全 u32 と Index::next の 0..4079 の全ての最大番号。
#[kani::proof]
#[kani::unwind(1)]
fn fls_index_rules() {
    let raw: u32 = kani::any();
    match Index::named(raw) {
        Named::Zero => assert_eq!(raw, 0),
        Named::Outside => assert!(raw >= LIMIT),
        Named::Slot(index) => assert!(raw >= 1 && raw < LIMIT && index.get() == raw),
    }
    let top: u32 = kani::any();
    kani::assume(top < LIMIT);
    match Index::next(top) {
        Some(index) => assert!(index.get() == top + 1 && index.get() >= 1 && index.get() < LIMIT),
        None => assert_eq!(top, LIMIT - 1),
    }
}
