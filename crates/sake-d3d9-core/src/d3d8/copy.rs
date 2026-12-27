//! CopyRects の写し一つを、塊のバイトと行を単位にした矩形と行き先にする計算。

#[cfg(test)]
mod tests;

use super::image::{Shape, Span, packing};
use sake_raster::geom::{Point, Rect};

/// 一つの写し: 元の矩形と、行き先の左上。
pub type Move = (Rect<i32>, (i32, i32));

/// 元と先の面の形。
#[derive(Clone, Copy, Debug)]
pub struct Between {
    /// 元。
    pub from: Shape,
    /// 先。
    pub into: Shape,
}

/// 写し `(rect, corner)` を、塊のバイトと行を単位にした元の矩形と行き先にする。
///
/// # 契約
/// - 拒む: 元か先の面から出るか、空か、塊の境に合わなければ `None`
/// - 後: 元の矩形 (左右はバイト、上下は塊の行) と、行き先のバイトと行 @test(sake_d3d9_core::d3d8::copy::tests::a_move_stays_inside_both_surfaces) @test(sake::guests d3d8init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[must_use]
pub fn settle((rect, corner): Move, Between { from, into }: Between) -> Option<(Rect<u32>, (u32, u32))> {
    let moved = rect.moved(Point { x: corner.0.checked_sub(rect.left)?, y: corner.1.checked_sub(rect.top)? })?;
    let fits = |rect: Rect<i32>, shape: Shape| Span { rect, front: 0, back: 1 }.fits(shape);
    if !fits(rect, from) || !fits(moved, into) {
        return None;
    }
    let packing = packing(from.format)?;
    let across = |at: i32| u32::try_from(at).ok()?.div_ceil(packing.side).checked_mul(packing.bytes);
    let down = |at: i32| Some(u32::try_from(at).ok()?.div_ceil(packing.side));
    Some((Rect { left: across(rect.left)?, top: down(rect.top)?, right: across(rect.right)?, bottom: down(rect.bottom)? }, (across(moved.left)?, down(moved.top)?)))
}
