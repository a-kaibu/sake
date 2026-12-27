//! コントロールなどの絵を組み立てるときに使う、文字の寸法と画素の決め方と枠の分け方。

#[cfg(kani)]
mod proofs;

use sake_geom::Point;
use sake_raster::gdi::region::Area;

/// 文字列の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSize {
    /// 幅 (文字の進みの和)。
    pub width: i64,
    /// 行の高さ (tmHeight)。
    pub height: i64,
    /// 行の上の高さ (tmAscent)。
    pub ascent: i64,
}

/// 文字の画素の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoothing {
    /// フォントの品質の通り。
    Font,
    /// 品質によらず、白黒の画素 (使えないコントロールの文字は、白黒の面に描いてから色を付けて写される)。
    Never,
}

/// 矩形の幅 1 の枠を、重ならない四つの辺に分ける。
///
/// # 契約
/// - 後: 上の辺・下の辺 (幅の全体) と、その間の左の辺・右の辺 @kani(gdi_look_edges_do_not_overlap)
#[must_use]
pub const fn edges(area: Area) -> [Area; 4] {
    let Area { left, top, right, bottom } = area;
    let (inner_top, inner_bottom) = (top.saturating_add(1), bottom.saturating_sub(1));
    [
        Area { left, top, right, bottom: inner_top },
        Area { left, top: inner_top, right: left.saturating_add(1), bottom: inner_bottom },
        Area { left: right.saturating_sub(1), top: inner_top, right, bottom: inner_bottom },
        Area { left, top: inner_bottom, right, bottom },
    ]
}

/// DC の装置の点 `at` に、面の中の原点 `by` を足した面の点。
#[must_use]
pub fn moved(at: Point<i64>, by: sake_raster::geom::Point<i32>) -> Point<i64> {
    Point { x: at.x.saturating_add(i64::from(by.x)), y: at.y.saturating_add(i64::from(by.y)) }
}

/// 面の画素 `(x, y)` がフォーカスの点線の点か: 面の中の原点 `by` の DC の装置の座標で x + y が奇数 (Windows 実機 guest/ctlbrush.golden)。
#[must_use]
pub fn dotted(Point { x, y }: Point<u32>, by: sake_raster::geom::Point<i32>) -> bool {
    (i64::from(x).wrapping_sub(i64::from(by.x))).wrapping_add(i64::from(y).wrapping_sub(i64::from(by.y))) & 1 != 0
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Point;

    proptest! {
        #[test]
        fn dots_follow_the_dc((x, y) in (0_u32..1000, 0_u32..1000), (across, down) in (0_u16..1000, 0_u16..1000)) {
            let by = sake_raster::geom::Point { x: i32::from(across), y: i32::from(down) };
            let origin = sake_raster::geom::Point { x: 0, y: 0 };
            let shifted = Point { x: x.wrapping_add(u32::from(across)), y: y.wrapping_add(u32::from(down)) };
            prop_assert_eq!(super::dotted(shifted, by), super::dotted(Point { x, y }, origin));
        }

        #[test]
        fn a_moved_point_comes_back((x, y) in (-1000_i64..1000, -1000_i64..1000), (across, down) in (-1000_i32..1000, -1000_i32..1000)) {
            let by = sake_raster::geom::Point { x: across, y: down };
            let back = sake_raster::geom::Point { x: across.wrapping_neg(), y: down.wrapping_neg() };
            prop_assert_eq!(super::moved(super::moved(Point { x, y }, by), back), Point { x, y });
        }
    }
}
