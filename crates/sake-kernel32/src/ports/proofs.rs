//! 完了ポートの動けるスレッドの上限の Kani ハーネス。

use crate::ports::limit_of;

/// 上限 0 は、少なくとも一つは動ける数になり、他はそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn port_limits() {
    let threads: u32 = kani::any();
    let limit = limit_of(threads);
    assert!(limit > 0 && (threads == 0 || limit == threads));
}
