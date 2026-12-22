//! ランタイムの側へ任せる部品の証明 (cargo kani)。

use super::{Pages, place_of};
use crate::win::user32::{Hwnd, Rect};

/// 部品の場所は長方形の左上と、逆転した軸を 0 にした大きさ。任意の長方形。
#[kani::proof]
#[kani::unwind(1)]
fn user_page_place() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let shown = kani::any();
    let place = place_of(Rect { left, top, right, bottom }, shown);
    assert_eq!((place.left, place.top, place.shown), (left, top, shown));
    assert_eq!(i64::from(place.width), (i64::from(right) - i64::from(left)).max(0));
    assert_eq!(i64::from(place.height), (i64::from(bottom) - i64::from(top)).max(0));
}

/// 部品は開いてから閉じるまでの間だけ開いていて、閉じるのは一度だけ。他の番号は開いていない。任意の番号。
#[kani::proof]
#[kani::unwind(3)]
fn user_page_lifetime() {
    let (view, other) = (Hwnd(kani::any()), Hwnd(kani::any()));
    let mut pages = Pages::<()>::default();
    assert!(!pages.is_open(view) && !pages.close(view));
    pages.open(view, ());
    assert_eq!(pages.is_open(other), other == view);
    assert!(pages.is_open(view));
    assert!(pages.close(view));
    assert!(!pages.is_open(view) && !pages.close(view));
}
