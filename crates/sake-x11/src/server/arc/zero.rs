//! 幅 0 の弧の画素 (Xorg の `miZeroArcPts`)。整数の計算は Xorg の桁に収まる。

use core::num::Wrapping;

use self::setup::{Frame, setup};
use super::Arc;

mod setup;
mod walk;

/// Xorg の `int`。
type Int = Wrapping<i64>;

const fn int(value: i64) -> Int {
    Wrapping(value)
}

/// 弧の画素の座標の並び。同じ画素が二度出る並びは、そのまま二度描く。
pub(super) fn pixels(arc: &Arc) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    if arc.width == 0 && arc.height == 0 {
        return out;
    }
    let mut setup = setup(arc);
    let Frame { x: left, y: top, x_far: right, y_far: bottom, w, h } = setup.frame;
    let mut walk = setup.walk;
    let mut mask = setup.mask;
    let mut put = |mask: u8, bit: u8, x: Int, y: Int| {
        if mask & (1 << bit) != 0 {
            out.push((x.0, y.0));
        }
    };
    if arc.width & 1 == 0 {
        put(mask, 1, right, top);
        put(mask, 3, right, bottom);
    }
    if setup.end.x == int(0) || setup.end.y == int(0) {
        mask = setup.end.mask;
        setup.end = setup.alternate_end;
    }
    let mut out_of_circle = Vec::new();
    if setup.whole && arc.width == arc.height && arc.width & 1 == 0 {
        let (middle, across, back) = (top + h, left + h, left - h);
        loop {
            let (x, y) = (walk.x, walk.y);
            out_of_circle.extend([(left + x, top + y), (left - x, top + y), (left - x, bottom - y), (left + x, bottom - y)]);
            if walk.a < int(0) {
                break;
            }
            out_of_circle.extend([(across - y, middle - x), (back + y, middle - x), (back + y, middle + x), (across - y, middle + x)]);
            walk.round();
        }
        let count = out_of_circle.len();
        if walk.x > int(1) && count >= 5 && out_of_circle.get(count.saturating_sub(1)) == out_of_circle.get(count.saturating_sub(5)) {
            out_of_circle.truncate(count.saturating_sub(4));
        }
        (walk.x, walk.y) = (w, h);
    } else if setup.whole {
        while walk.y < h || walk.x < w {
            walk.shift(h);
            let (x, y) = (walk.x, walk.y);
            out_of_circle.extend([(left + x, top + y), (right - x, top + y), (right - x, bottom - y), (left + x, bottom - y)]);
            walk.step();
        }
    } else {
        while walk.y < h || walk.x < w {
            walk.shift(h);
            let (x, y) = (walk.x, walk.y);
            if x == setup.start.x || y == setup.start.y {
                mask = setup.start.mask;
                setup.start = setup.alternate_start;
            }
            put(mask, 0, left + x, top + y);
            put(mask, 1, right - x, top + y);
            put(mask, 2, right - x, bottom - y);
            put(mask, 3, left + x, bottom - y);
            if x == setup.end.x || y == setup.end.y {
                mask = setup.end.mask;
                setup.end = setup.alternate_end;
            }
            walk.step();
        }
    }
    let (x, y) = (walk.x, walk.y);
    if x == setup.start.x || y == setup.start.y {
        mask = setup.start.mask;
    }
    let mut tail = Vec::new();
    let mut last = |bit: u8, x: Int, y: Int| {
        if mask & (1 << bit) != 0 {
            tail.push((x.0, y.0));
        }
    };
    last(0, left + x, top + y);
    last(2, right - x, bottom - y);
    if arc.height & 1 != 0 {
        last(1, right - x, top + y);
        last(3, left + x, bottom - y);
    }
    out.extend(out_of_circle.into_iter().map(|(x, y)| (x.0, y.0)));
    out.extend(tail);
    out
}
