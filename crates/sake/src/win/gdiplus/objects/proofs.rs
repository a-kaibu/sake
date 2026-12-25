//! 渡すポインタの番号 (`next_handle`) の、全ての値についての性質。

use super::next_handle;

/// 渡すポインタは NULL でない 8 の倍数で、渡した数が違えば違う。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_matrix_handles_differ() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    kani::assume(one != other);
    if let (Some(a), Some(b)) = (next_handle(one), next_handle(other)) {
        assert!(a != 0 && b != 0 && a != b);
        assert!(a % 8 == 0 && b % 8 == 0);
    }
}
