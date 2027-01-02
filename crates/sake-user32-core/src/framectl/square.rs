//! チェックボックスとラジオボタンを描く正方形: 短い辺を一辺にして矩形の中ほどに置く (端数は切り捨て)。

/// 描く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Square {
    /// 矩形が空。
    Empty,
    /// 左上と一辺。
    At { x: i32, y: i32, side: i32 },
}

/// `rect` (左・上・右・下) の中の正方形。一辺が `most` より長ければ `None`。
pub(super) fn square(rect: [i32; 4], most: i32) -> Option<Square> {
    let [left, top, right, bottom] = rect;
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let side = width.min(height);
    if side <= 0 {
        return Some(Square::Empty);
    }
    if side > most {
        return None;
    }
    let x = left.saturating_add(width.saturating_sub(side) / 2);
    let y = top.saturating_add(height.saturating_sub(side) / 2);
    Some(Square::At { x, y, side })
}
