//! 楕円と丸い角の矩形の箱の証明。

use super::Reach;

/// 箱の両端: 32 ビットで折り返さない任意の座標で、`Filled` は左上が 1/4 画素外、右下が `Framed` より 3/4 画素内で、両端の画素の中心
/// (16 の倍数) は、左上の画素から右下の一つ手前の画素までだけが中に入る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_extent_ends() {
    let (lo, hi): (i32, i32) = kani::any();
    kani::assume(lo.unsigned_abs() < 1 << 26 && hi.unsigned_abs() < 1 << 26);
    assert_eq!(Reach::Framed.ends(lo..hi), lo * 16..hi * 16 - 16);
    let std::ops::Range { start: from, end: to } = Reach::Filled.ends(lo..hi);
    let at: i32 = kani::any();
    kani::assume(at.unsigned_abs() < 1 << 26);
    assert_eq!(from <= at * 16 && at * 16 <= to, lo <= at && at <= hi - 2);
}
