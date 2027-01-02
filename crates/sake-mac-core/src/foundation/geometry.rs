//! Foundation の矩形の関数の計算。値は実機の記録 (`guest/mac/golden/appkit-constants.stdout`)。

use crate::appkit::screen::Frame;

/// `NSDivideRect` の切り取る辺 (`NSRectEdge`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// x の小さい側。
    MinX,
    /// y の小さい側。
    MinY,
    /// x の大きい側。
    MaxX,
    /// y の大きい側。
    MaxY,
}

impl Edge {
    /// `NSRectEdge` の値。
    ///
    /// # 契約
    /// - 後: 0 から 3 の順 @test(sake-mac-core foundation::geometry::tests::answers_as_recorded)
    #[must_use]
    pub const fn from_value(value: u64) -> Option<Edge> {
        match value {
            0 => Some(Self::MinX),
            1 => Some(Self::MinY),
            2 => Some(Self::MaxX),
            3 => Some(Self::MaxY),
            _ => None,
        }
    }
}

/// `NSEqualSizes`。
///
/// # 契約
/// - 後: 幅と高さが同じ @test(sake-mac-core foundation::geometry::tests::answers_as_recorded)
#[must_use]
pub fn equal_sizes([width, height]: [f64; 2], [other_width, other_height]: [f64; 2]) -> bool {
    width == other_width && height == other_height
}

/// 面積の無い矩形か。
fn empty(rect: Frame) -> bool {
    !(rect.width > 0.0 && rect.height > 0.0)
}

/// `NSIntersectsRect`: どちらも面積があり、重なる所に面積がある。
///
/// # 契約
/// - 後: 両方に含まれる点があること @test(sake-mac-core foundation::geometry::tests::intersecting_rects_share_a_cell)
#[must_use]
pub fn intersects(a: Frame, b: Frame) -> bool {
    !empty(a) && !empty(b) && a.x.max(b.x) < (a.x + a.width).min(b.x + b.width) && a.y.max(b.y) < (a.y + a.height).min(b.y + b.height)
}

/// `NSPointInRect`: 小さい側の辺は含み、大きい側の辺は含まない。
///
/// # 契約
/// - 後: 実機の記録の通り @test(sake-mac-core foundation::geometry::tests::answers_as_recorded)
#[must_use]
pub fn contains(rect: Frame, [x, y]: [f64; 2]) -> bool {
    rect.x <= x && x < rect.x + rect.width && rect.y <= y && y < rect.y + rect.height
}

/// `NSDivideRect`: `edge` の側から `amount` (辺の長さまで) を切り取った部分と、残り。
///
/// # 契約
/// - 後: 二つの部分は元の矩形を分ける @test(sake-mac-core foundation::geometry::tests::the_parts_cover_the_rect_once)
#[must_use]
pub fn divide(rect: Frame, amount: f64, edge: Edge) -> [Frame; 2] {
    let Frame { x, y, width, height } = rect;
    match edge {
        Edge::MinX | Edge::MaxX => {
            let part = amount.min(width);
            let rest = width - part;
            let (near, far) = if edge == Edge::MinX { (x, x + part) } else { (x + width - part, x) };
            [Frame { x: near, width: part, ..rect }, Frame { x: far, width: rest, ..rect }]
        }
        Edge::MinY | Edge::MaxY => {
            let part = amount.min(height);
            let rest = height - part;
            let (near, far) = if edge == Edge::MinY { (y, y + part) } else { (y + height - part, y) };
            [Frame { y: near, height: part, ..rect }, Frame { y: far, height: rest, ..rect }]
        }
    }
}

#[cfg(test)]
mod tests;
