//! 列の状態の語の、任意の印についての性質。

use crate::Point;
use crate::message::TickCount;
use crate::queue::Last;
use crate::retrieve::{DOUBLE_CLICK_TIME, within_double_click};

/// 任意の時刻: 二度押しと数えるのは、最初の押しから 500 ミリ秒までだけ (時刻が回っても同じ)。
#[kani::proof]
#[kani::unwind(1)]
fn user_double_click_time() {
    let (first, after): (u32, u32) = kani::any();
    assert_eq!(DOUBLE_CLICK_TIME, 500);
    assert_eq!(within_double_click(first, first.wrapping_add(after)), after < 501);
}
