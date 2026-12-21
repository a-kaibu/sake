//! クラスのウィンドウの数の証明。

use super::Usage;

/// クラスのウィンドウの数: 作れば生きていて作ったことがあり、作った直後に消せば生きている数は元に戻り、作ったことは残る。任意の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_usage() {
    let fresh = Usage::default();
    assert!(!fresh.alive() && !fresh.ever() && fresh.closed() == fresh);
    let once = fresh.created();
    assert!(once.alive() && once.ever());
    assert!(!once.closed().alive() && once.closed().ever());
    let any = Usage(kani::any());
    assert!(any.created().alive() && any.created().ever());
    assert!(!any.alive() || any.ever());
    assert_eq!(any.closed().ever(), any.ever());
    if any.ever() && any.created() != any {
        assert_eq!(any.created().closed(), any);
    }
}
