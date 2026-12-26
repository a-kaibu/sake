//! 共有の条件の検査。表の動きは sake の tests/files.rs の模型、Windows 実機との照合は guest/closedel.c と guest/filerights.c の縦断試験。

use super::SecurityRights;
use super::{Access, Opening, Share};

/// 任意の開き方。
fn any() -> Opening {
    let access = Access { read: kani::any(), write: kani::any(), delete: kani::any(), attributes: kani::any(), security: SecurityRights::NONE };
    Opening { access, share: Share { read: kani::any(), write: kani::any(), delete: kani::any() }, vanishes: kani::any() }
}

/// 衝突は順に依らず、読む・書く・消すのどれかを一方が求めてもう一方が許さないときだけ起きる。属性だけの開き方は衝突しない。
#[kani::proof]
#[kani::unwind(1)]
fn share_rules() {
    let (a, b) = (any(), any());
    assert_eq!(a.clashes(b), b.clashes(a));
    assert!(a.reads_host() || a.access.write);
    assert!(a.reads_host() == a.access.read || !a.access.write);
    let refused = |asked: Opening, held: Opening| {
        (asked.access.read && !held.share.read) || (asked.access.write && !held.share.write) || (asked.access.delete && !held.share.delete)
    };
    let quiet = |one: Opening| !(one.access.read || one.access.write || one.access.delete);
    assert_eq!(a.clashes(b), !quiet(a) && !quiet(b) && (refused(a, b) || refused(b, a)));
}
