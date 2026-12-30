//! RECT の関数の規則 (guest/gdirect.golden で測った)。幅か高さが 0 か負の矩形は空。

#[cfg(kani)]
mod proofs;
pub mod calls;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect};

/// 空か: 幅か高さが 0 か負。
///
/// # 契約
/// - 後: `right <= left` か `bottom <= top` なら真 @test(the_rect_sets_are_exact)
#[must_use]
pub const fn empty(rect: Rect<i32>) -> bool {
    rect.right <= rect.left || rect.bottom <= rect.top
}

/// 左右に `by.x`、上下に `by.y` だけ広げる。
///
/// # 契約
/// - 後: 左右に dx、上下に dy だけ広げる。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements) @kani(user_rect_displacements)
#[must_use]
pub const fn inflate(rect: Rect<i32>, by: Point<i32>) -> Rect<i32> {
    Rect { left: rect.left.wrapping_sub(by.x), top: rect.top.wrapping_sub(by.y), right: rect.right.wrapping_add(by.x), bottom: rect.bottom.wrapping_add(by.y) }
}

/// 全体を `by` だけ平行移動する。
///
/// # 契約
/// - 後: 全体を dx・dy だけ平行移動する。32 ビットで回り、逆転を直さない @test(exhaustive_rect_displacements) @kani(user_rect_displacements)
#[must_use]
pub const fn offset(rect: Rect<i32>, by: Point<i32>) -> Rect<i32> {
    Rect { left: rect.left.wrapping_add(by.x), top: rect.top.wrapping_add(by.y), right: rect.right.wrapping_add(by.x), bottom: rect.bottom.wrapping_add(by.y) }
}

/// 左上を原点にする。裏返った辺は裏返ったまま (右か下が負)。
///
/// # 契約
/// - 後: 左上は 0、右下は元の右下から左上を引いた値。32 ビットで回る @test(the_origin_keeps_the_extent) @test(sake::guests rebar::the_default_host_matches_windows)
#[must_use]
pub const fn at_origin(rect: Rect<i32>) -> Rect<i32> {
    Rect { left: 0, top: 0, right: rect.right.wrapping_sub(rect.left), bottom: rect.bottom.wrapping_sub(rect.top) }
}

/// 全ての欄が 0 の矩形。
const NOTHING: Rect<i32> = Rect { left: 0, top: 0, right: 0, bottom: 0 };

/// 二つを囲む矩形。
///
/// # 契約
/// - 後: 空でない入力を囲む最小の矩形。両方空なら 0 の矩形 @test(the_rect_sets_are_exact) @test(a_union_holds_both)
#[must_use]
pub fn union(a: Rect<i32>, b: Rect<i32>) -> Rect<i32> {
    match (empty(a), empty(b)) {
        (true, true) => NOTHING,
        (true, false) => b,
        (false, true) => a,
        (false, false) => Rect { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) },
    }
}

/// 二つの重なり。
///
/// # 契約
/// - 後: 重なりの矩形。接するだけなら空で、空なら 0 の矩形 @test(the_rect_sets_are_exact) @test(an_intersection_is_in_both)
#[must_use]
pub fn intersection(a: Rect<i32>, b: Rect<i32>) -> Rect<i32> {
    let overlap = Rect { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    if empty(overlap) { NOTHING } else { overlap }
}

/// `a` から `b` を引いた残りを囲む矩形。
///
/// # 契約
/// - 後: a から b を引いた点を囲む最小の矩形。a が初めから空ならそのまま、全部引かれたら 0 @test(the_rect_sets_are_exact) @test(a_difference_stays_in_the_first)
#[must_use]
pub fn difference(a: Rect<i32>, b: Rect<i32>) -> Rect<i32> {
    let overlap = intersection(a, b);
    if empty(overlap) {
        return a;
    }
    if overlap == a {
        return NOTHING;
    }
    // 端の帯が一辺を覆うときだけ、残る部分を囲む矩形が小さくなる。
    let covers_height = overlap.top == a.top && overlap.bottom == a.bottom;
    let covers_width = overlap.left == a.left && overlap.right == a.right;
    if covers_height {
        if overlap.left == a.left {
            return Rect { left: overlap.right, ..a };
        }
        if overlap.right == a.right {
            return Rect { right: overlap.left, ..a };
        }
    }
    if covers_width {
        if overlap.top == a.top {
            return Rect { top: overlap.bottom, ..a };
        }
        if overlap.bottom == a.bottom {
            return Rect { bottom: overlap.top, ..a };
        }
    }
    a
}
