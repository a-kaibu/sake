//! 完了ポートの Kani ハーネス。

use crate::ports::limit_of;
use sake::win::kernel32::ports::releases;

/// 渡すのは、知らせと待つスレッドがあり、上限に届いていないときだけ。上限 0 は、少なくとも一つは動ける数になる。
#[kani::proof]
#[kani::unwind(1)]
fn port_releases() {
    let (packets, waiters, running, threads): (usize, usize, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let limit = limit_of(threads);
    assert!(limit > 0 && (threads == 0 || limit == threads));
    assert_eq!(releases(packets, waiters, running, limit), packets != 0 && waiters != 0 && running < limit);
    assert!(!releases(packets, waiters, limit, limit));
}
