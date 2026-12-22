//! 重なりの先頭の証明。

use super::{Kin, Standing, layer, raised_front};

/// 先頭へ動かしたウィンドウが先頭にいないのは、組のあるウィンドウを組ごと動かしたときだけ。全ての立場。
#[kani::proof]
#[kani::unwind(1)]
fn user_raised_front() {
    let standing = Standing { grouped: kani::any(), front: kani::any() };
    let alone: bool = kani::any();
    assert_eq!(!raised_front(standing, alone), standing.grouped && !alone);
}

/// 重なりの順の段: 最前面のものは他の全てより前で、同じ側の中では動かしたもの、同じ組のもの、他の順。段が同じなのは、両方とも同じときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_stack_layers() {
    let any = || match kani::any::<u8>() % 3 {
        0 => Kin::Moved,
        1 => Kin::Relative,
        _ => Kin::Stranger,
    };
    let (left, right): (bool, bool) = (kani::any(), kani::any());
    let (one, other) = (any(), any());
    let (above, below) = (layer(left, one), layer(right, other));
    assert_eq!(above == below, left == right && one == other);
    if left && !right {
        assert!(above < below);
    }
    if left == right && one == Kin::Moved && other != Kin::Moved {
        assert!(above < below);
    }
    if left == right && one == Kin::Relative && other == Kin::Stranger {
        assert!(above < below);
    }
}
