//! 画面に付いて動く値の証明 (docs/proofs.tsv)。

use sake_geom::{Rect, Size};

use super::{Metric, floored, on_screen};

/// 幅の側の番号は幅の差、高さの側は高さの差だけ動き、他は変わらない。
#[kani::proof]
#[kani::unwind(6)]
fn user_screen_metrics_follow_the_screen() {
    let index: i32 = kani::any();
    let value: i32 = kani::any();
    kani::assume((-4096..=4096).contains(&value));
    let screen = Size { width: kani::any::<i32>(), height: kani::any::<i32>() };
    kani::assume((640..=8192).contains(&screen.width) && (480..=8192).contains(&screen.height));
    let moved = on_screen(screen, Metric { index, value }).wrapping_sub(value);
    let expected = match index {
        0 | 16 | 59 | 61 | 78 => screen.width - 1024,
        1 | 17 | 60 | 62 | 79 => screen.height - 768,
        _ => 0,
    };
    assert_eq!(moved, expected);
}

/// 手続きが小さい範囲を答えても、動かす大きさは下限より小さくならず、それ以上なら変わらない。左上は同じ。任意の長方形。
#[kani::proof]
#[kani::unwind(1)]
fn user_tracked_floor() {
    let (left, top, right, bottom): (i32, i32, i32, i32) = kani::any();
    let min = Size { width: kani::any::<i32>(), height: kani::any::<i32>() };
    let got = floored(Rect { left, top, right, bottom }, min);
    assert_eq!((got.left, got.top), (left, top));
    let (least_right, least_bottom) = (left.saturating_add(min.width), top.saturating_add(min.height));
    assert_eq!(got.right, if right < least_right { least_right } else { right });
    assert_eq!(got.bottom, if bottom < least_bottom { least_bottom } else { bottom });
}
