//! 矩形と向きの計算の Kani の証明。

use super::{Rect, Size, Turn, index, joined};

/// どの値でもよい大きさ。
fn any_size() -> Size {
    Size { width: kani::any(), height: kani::any() }
}

/// どの値でもよい矩形。
fn any_rect() -> Rect {
    Rect { x: kani::any(), y: kani::any(), size: any_size() }
}

/// 広い整数で、矩形が大きさの中にあるか。
fn inside(size: Size, rect: Rect) -> bool {
    u64::from(rect.x) + u64::from(rect.size.width) <= u64::from(size.width) && u64::from(rect.y) + u64::from(rect.size.height) <= u64::from(size.height)
}

/// 矩形の中の矩形は、内側に収まるときだけ作られ、外の絵からもはみ出さない。
#[kani::proof]
#[kani::unwind(1)]
fn inner_rectangles_stay_inside() {
    let (picture, outer, inner) = (any_size(), any_rect(), any_rect());
    assert!(picture.holds(outer) == inside(picture, outer));
    kani::assume(inside(picture, outer));
    match outer.part(inner) {
        Some(part) => {
            assert!(inside(outer.size, inner) && inside(picture, part));
            assert!(u64::from(part.x) == u64::from(outer.x) + u64::from(inner.x) && u64::from(part.y) == u64::from(outer.y) + u64::from(inner.y));
        }
        None => assert!(!inside(outer.size, inner)),
    }
}

/// 向きを変えた絵の矩形の中の画素は、矩形ごとに求めても絵全体で求めても、元の絵の同じ画素になる。
#[kani::proof]
#[kani::unwind(1)]
fn turned_rectangles_show_the_same_pixels() {
    let turn = Turn::of_options(kani::any());
    let (picture, shown) = (any_size(), any_rect());
    let found = turn.source(picture, shown);
    assert!(found.is_some() == inside(turn.size(picture), shown));
    if let Some(rect) = found {
        // 裏返す向きは反対の端から同じだけ離れる。
        let (x, y) = if turn.swaps() { (shown.y, shown.x) } else { (shown.x, shown.y) };
        assert!(if turn.across() { picture.width - rect.x - rect.size.width == x } else { rect.x == x });
        assert!(if turn.down() { picture.height - rect.y - rect.size.height == y } else { rect.y == y });
        assert!(inside(picture, rect) && rect.size == turn.size(shown.size));
        // 矩形の中の一画素 (x, y) を、矩形の元と絵全体の二通りで求める。
        let one = Rect { x: kani::any(), y: kani::any(), size: Size { width: 1, height: 1 } };
        kani::assume(inside(shown.size, one));
        let through = turn.source(rect.size, one).and_then(|inner| rect.part(inner));
        let direct = shown.part(one).and_then(|pixel| turn.source(picture, pixel));
        assert!(through.is_some() && through == direct);
    }
}

/// ずらしたバイトの各ビットは、元の並びの `shift` だけ後ろのビット。
#[kani::proof]
#[kani::unwind(1)]
fn shifted_bytes_join_their_neighbors() {
    let (high, low): (u8, u8) = kani::any();
    let (shift, at): (u32, u32) = kani::any();
    kani::assume(shift <= 8 && at < 8);
    let wide = u32::from(high) << 8 | u32::from(low);
    assert!((joined(high, low, shift) >> (7 - at)) & 1 == u8::from(wide >> (15 - at - shift) & 1 == 1));
}

/// 番目にした数は同じ数。
#[kani::proof]
#[kani::unwind(1)]
fn counts_become_indices() {
    let count: u32 = kani::any();
    assert!(u32::try_from(index(count)) == Ok(count));
}
