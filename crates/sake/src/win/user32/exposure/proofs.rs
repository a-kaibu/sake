//! 描き直す所の座標の証明。

use super::within;
use crate::win::user32::Rect;

/// 画面の長方形は、原点の分だけずれて、大きさを変えずに範囲になる。任意の i32 の四辺と原点。
#[kani::proof]
#[kani::unwind(5)]
fn user_exposure_within() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let area = within(Rect { left, top, right, bottom }, (x, y));
    let (x, y) = (i64::from(x), i64::from(y));
    assert_eq!([area.left + x, area.top + y, area.right + x, area.bottom + y], [left, top, right, bottom].map(i64::from));
}
