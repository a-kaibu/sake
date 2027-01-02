//! スクロールの矢印の三角と、状態の旗のとおりの記号の塗り方。

use sake_geom::Rect;

use super::{HILIGHT, HOT, HOTLIGHT, INACTIVE, PUSHED, SHADOW, TEXT};
use crate::scrollctl::glyph::{self, Toward};

/// 矢印の三角の塗り。
pub(super) fn arrow(toward: Toward, flags: u32, rect: [i32; 4]) -> Option<Vec<([i32; 4], u8)>> {
    let [left, top, right, bottom] = rect;
    let side = right.saturating_sub(left).min(bottom.saturating_sub(top));
    if side > glyph::MOST_SIDE {
        return None;
    }
    let runs = glyph::runs(toward, Rect { left, top, right, bottom });
    let runs: Vec<[i32; 4]> = runs.iter().map(|run| [run.left, run.top, run.right, run.bottom]).collect();
    Some(inked(&runs, flags))
}

/// 記号の画素の矩形 `runs` を、状態の旗のとおりの色と位置で塗る。
pub(super) fn inked(runs: &[[i32; 4]], flags: u32) -> Vec<([i32; 4], u8)> {
    let passes: &[(i32, u8)] = if flags & INACTIVE != 0 {
        &[(1, HILIGHT), (0, SHADOW)]
    } else if flags & HOT != 0 {
        &[(0, HOTLIGHT)]
    } else if flags & PUSHED != 0 {
        &[(1, TEXT)]
    } else {
        &[(0, TEXT)]
    };
    let mut fills = Vec::with_capacity(runs.len().saturating_mul(passes.len()));
    for &(by, color) in passes {
        for &[left, top, right, bottom] in runs {
            fills.push(([left.saturating_add(by), top.saturating_add(by), right.saturating_add(by), bottom.saturating_add(by)], color));
        }
    }
    fills
}
