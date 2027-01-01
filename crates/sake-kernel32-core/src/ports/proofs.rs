//! 完了ポートの Kani ハーネス。

use super::attach::{limit_of, quieter};
use super::releases;
use crate::pipe::table::types::Quiet;

/// 渡すのは、知らせと待つスレッドがあり、上限に届いていないときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn port_releases() {
    let (packets, waiters, running, limit): (usize, usize, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    assert_eq!(releases(packets, waiters, running, limit), packets != 0 && waiters != 0 && running < limit);
    assert!(!releases(packets, waiters, limit, limit));
}

/// 上限 0 は、少なくとも一つは動ける数になり、他はそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn port_limits() {
    let threads: u32 = kani::any();
    let limit = limit_of(threads);
    assert!(limit > 0 && (threads == 0 || limit == threads));
}

/// 旗は足すだけで消えず、知らないビットと、FILE_FLAG_OVERLAPPED でないファイルの 0 でない旗は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_notification_modes() {
    let flags: u32 = kani::any();
    let before = if kani::any() { Some(Quiet { port: kani::any(), handle: kani::any() }) } else { None };
    let after = quieter(before, flags);
    assert_eq!(after.is_some(), flags <= 3 && (before.is_some() || flags == 0));
    if let Some(after) = after {
        let before = before.unwrap_or_default();
        assert_eq!(after, Quiet { port: before.port || flags & 1 != 0, handle: before.handle || flags & 2 != 0 });
    }
}
