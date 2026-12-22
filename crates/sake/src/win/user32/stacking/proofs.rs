//! 重なりの先頭の証明。

use super::{Standing, raised_front};

/// 先頭へ動かしたウィンドウが先頭にいないのは、組のあるウィンドウを組ごと動かしたときだけ。全ての立場。
#[kani::proof]
#[kani::unwind(1)]
fn user_raised_front() {
    let standing = Standing { grouped: kani::any(), front: kani::any() };
    let alone: bool = kani::any();
    assert_eq!(!raised_front(standing, alone), standing.grouped && !alone);
}
