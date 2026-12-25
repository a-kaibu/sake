//! 権限の旗の性質。

use super::protection;
use kome::Access;

/// 任意の旗について、書けるのと実行できるのは旗の通りで、読めるのは三つの旗のどれかがあるときちょうど。
#[kani::proof]
#[kani::unwind(1)]
fn linux_page_protection() {
    let bits: u32 = kani::any();
    let prot = protection(bits);
    assert_eq!(prot.allows(Access::Write), bits & 2 != 0);
    assert_eq!(prot.allows(Access::Execute), bits & 4 != 0);
    assert_eq!(prot.allows(Access::Read), bits & 7 != 0);
}

/// 利用者の番地の範囲の任意の先頭について、大きなページの境に揃えた番地は、先頭より上で 2 MiB 以内にある境。
#[kani::proof]
#[kani::unwind(1)]
fn linux_huge_page_boundary() {
    let start: u64 = kani::any();
    kani::assume(start <= 1 << 48);
    let huge = 0x20_0000;
    let aligned = super::highest_aligned(start, huge);
    assert!(aligned > start && aligned - start <= huge && aligned & (huge - 1) == 0);
}
