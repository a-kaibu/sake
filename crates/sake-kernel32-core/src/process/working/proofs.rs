//! ワーキングセットの大きさの決まりの、全ての 32 ビットの組についての性質。

use super::{Change, Limits, resized};

/// 置く大きさは最小が最大以下で、20 ページ以上。
#[kani::proof]
#[kani::unwind(1)]
fn working_sizes() {
    let (least, most): (u32, u32) = (kani::any(), kani::any());
    if let Ok(Change::To(limits)) = resized(Limits { least, most }) {
        assert!(limits.least <= limits.most && limits.least >= 0x14000);
    }
}
