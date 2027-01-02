//! 道の切り抜き。道を滑らかにせず塗る画素が切り抜きになる (guest/gdipclp.golden)。

use sake_geom::FillRule;
use sake_geom::Size;
use sake_vector::real::Real;

use super::{Area, Block};
use crate::Point;
use crate::paint::area::Reach;
use crate::paint::cover::{Cover, Line};
use crate::stroke::figures;

/// 切り抜きにできる道の点の、装置の座標の上限。
const FARTHEST: i32 = 4096;

/// 滑らかにしない塗りの縁の滑らかさ。
const ALIASED: u32 = 3;

/// 装置の画素の点と種類の道 `nodes` を塗り方 `rule` で滑らかにせず塗る画素の切り抜き。
///
/// 塗りの形は負の列と行を持たないので、負の点のある道は画素の整数の量だけ正へずらして塗り、切り抜きを戻す。
///
/// 点が `[-4096, 4096]` の外か、有限でないか、ベジエの点がそろわないか、道が折れ線にできなければ `None`。
///
/// # 契約
/// - 後: 上の画素 @proptest(sake_gdiplus_rules::clip::tests::a_rectangle_path_clips_its_pixels)
#[must_use]
pub fn covered(nodes: &[(Point, u8)], rule: FillRule) -> Option<Area> {
    let inside = |value: Real| Real::from_int(-FARTHEST).at_most(value) && value.at_most(Real::from_int(FARTHEST));
    if !nodes.iter().all(|(at, _)| inside(at.x) && inside(at.y)) {
        return None;
    }
    let negative = nodes.iter().any(|(at, _)| at.x.below(Real::ZERO) || at.y.below(Real::ZERO));
    let shift = if negative { FARTHEST } else { 0 };
    let moved: Vec<(Point, u8)> = nodes.iter().map(|&(at, kind)| (Point { x: at.x + Real::from_int(shift), y: at.y + Real::from_int(shift) }, kind)).collect();
    let side = FARTHEST.unsigned_abs().checked_mul(2)?;
    let size = Size { width: side, height: side };
    let shape = match figures(&moved, rule, ALIASED)? {
        Reach::Touches(Some(Cover::Shape(shape))) => shape,
        Reach::Outside => return Some(Area::of(Block { left: 0, top: 0, right: 0, bottom: 0 })),
        Reach::Touches(_) | Reach::TooLarge => return None,
    };
    let mut blocks: Vec<Block> = Vec::new();
    // 直前の行と同じ並びは、下の端を伸ばす。
    let mut open: Vec<usize> = Vec::new();
    for y in shape.lines(size.height) {
        let strip = shape.strip(Line { y, width: size.width });
        let mut runs: Vec<(i32, i32)> = Vec::new();
        for (x, count) in strip.columns().zip(&strip.counts) {
            let x = i32::try_from(x).ok()?;
            if *count == 0 {
                continue;
            }
            match runs.last_mut() {
                Some((_, right)) if *right == x => *right = x.checked_add(1)?,
                _ => runs.push((x, x.checked_add(1)?)),
            }
        }
        let top = i32::try_from(y).ok()?;
        let bottom = top.checked_add(1)?;
        let mut next = Vec::new();
        for (left, right) in runs {
            let same = open.iter().copied().find(|&at| blocks.get(at).is_some_and(|block| block.left == left && block.right == right && block.bottom == top));
            if let Some(at) = same {
                blocks.get_mut(at)?.bottom = bottom;
                next.push(at);
            } else {
                next.push(blocks.len());
                blocks.push(Block { left, top, right, bottom });
            }
        }
        open = next;
    }
    let back = |value: i32| value.checked_sub(shift);
    let blocks = blocks.into_iter().map(|Block { left, top, right, bottom }| Some(Block { left: back(left)?, top: back(top)?, right: back(right)?, bottom: back(bottom)? })).collect::<Option<Vec<_>>>()?;
    Some(Area::disjoint(blocks))
}
