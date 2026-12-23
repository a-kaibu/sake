//! 重なりの先頭の証明。

use super::{Kin, Standing, held_layer, layer, raised_front};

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

/// 前面にいないプロセスの重なりの順の段: 前にいたものは間柄によらず同じ段で全ての他より前、残りは動かしたもの、同じ組のもの、他の順。
#[kani::proof]
#[kani::unwind(1)]
fn user_stack_held() {
    let any = || match kani::any::<u8>() % 3 {
        0 => Kin::Moved,
        1 => Kin::Relative,
        _ => Kin::Stranger,
    };
    let (one, other) = (any(), any());
    assert_eq!(held_layer(true, one), held_layer(true, other));
    assert!(held_layer(true, one) < held_layer(false, other));
    assert_eq!(held_layer(false, one) == held_layer(false, other), one == other);
    if one == Kin::Moved && other != Kin::Moved {
        assert!(held_layer(false, one) < held_layer(false, other));
    }
    if one == Kin::Relative && other == Kin::Stranger {
        assert!(held_layer(false, one) < held_layer(false, other));
    }
}
