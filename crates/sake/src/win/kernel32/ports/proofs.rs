//! 完了ポートの Kani ハーネス。

use super::releases;

/// 渡すのは、知らせと待つスレッドがあり、上限に届いていないときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn port_releases() {
    let (packets, waiters, running, limit): (usize, usize, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    assert_eq!(releases(packets, waiters, running, limit), packets != 0 && waiters != 0 && running < limit);
    assert!(!releases(packets, waiters, limit, limit));
}
