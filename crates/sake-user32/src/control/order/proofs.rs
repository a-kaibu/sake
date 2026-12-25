//! 重ね順を替える入れ直しの位置 (`reinsert_at`) の性質。並びの全体の動きは試験 control_moves_right_after_the_sibling、
//! Windows 実機との照合は guest/richedit.c の縦断試験。

use super::reinsert_at;

/// 長さ 4 までの並びで、`from` の子を抜いて入れ直した位置の一つ前が元の `at` の子 (入れ直した子は `at` の子のすぐ後)。
#[kani::proof]
#[kani::unwind(1)]
fn reorder_index() {
    let from: usize = kani::any();
    let at: usize = kani::any();
    kani::assume(from < 4 && at < 4);
    let Some(to) = reinsert_at(from, at) else {
        assert_eq!(from, at);
        return;
    };
    // 抜いた後の並びでの元の `at` の子の位置。
    let after_removed = if from < at { at - 1 } else { at };
    assert_eq!(to, after_removed + 1);
    assert!(to <= 3);
}
