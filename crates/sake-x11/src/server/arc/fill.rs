//! 弧の塗り (Xorg の `miFillArc`)。塗る所を高さ 1 の横の区間にする。

use core::num::Wrapping;

use self::slice::Slice;
use super::Arc;
use super::angle::FULL;

mod slice;

type Int = Wrapping<i64>;

const fn int(value: i64) -> Int {
    Wrapping(value)
}

/// 楕円を上下の端から歩く値 (`miFillArcSetup`)。
struct Ellipse {
    x: Int,
    y: Int,
    e: Int,
    xk: Int,
    xm: Int,
    yk: Int,
    ym: Int,
    dx: Int,
    dy: Int,
    left: Int,
    top: Int,
}

impl Ellipse {
    fn new(arc: &Arc) -> Ellipse {
        let (width, height) = (int(i64::from(arc.width)), int(i64::from(arc.height)));
        let odd = int(i64::from(arc.width & 1));
        let y = height >> 1;
        let dx = int(1) - odd;
        let mut found = Ellipse {
            x: int(0),
            y,
            e: int(0),
            xk: int(0),
            xm: int(8),
            yk: y << 3,
            ym: int(8),
            dx,
            dy: int(i64::from(arc.height & 1)),
            left: int(i64::from(arc.x)) + (width >> 1) + odd,
            top: int(i64::from(arc.y)) + y,
        };
        if arc.width == arc.height {
            if dx == int(0) {
                found.e = int(-1);
            } else {
                found.y += int(1);
                found.yk += int(4);
                found.xk = int(-4);
                found.e = -(found.y << 3);
            }
        } else {
            found.ym = (width * width) << 3;
            found.xm = (height * height) << 3;
            found.yk = found.y * found.ym;
            if found.dy == int(0) {
                found.yk -= found.ym >> 1;
            }
            if dx == int(0) {
                found.e = -(found.xm >> 3);
            } else {
                found.y += int(1);
                found.yk += found.ym;
                found.xk = -(found.xm >> 1);
                found.e = found.xk - found.yk;
            }
        }
        found
    }

    /// 一行進んで、その行の幅を返す (`MIFILLARCSTEP`)。
    fn step(&mut self) -> Int {
        self.e += self.yk;
        while self.e >= int(0) {
            self.x += int(1);
            self.xk -= self.xm;
            self.e += self.xk;
        }
        self.y -= int(1);
        self.yk -= self.ym;
        let width = (self.x << 1) + self.dx;
        if self.e == self.xk && width > int(1) { width - int(1) } else { width }
    }
}

/// 行 `y` の、`from` から `to` まで (両端を含む) の区間。
fn put(out: &mut Vec<(i64, i64, i64)>, y: Int, from: Int, to: Int) {
    if to >= from {
        out.push((from.0, y.0, (to - from + int(1)).0));
    }
}

/// 塗る区間 (左, 行, 幅)。`pie` は arc-mode の `PieSlice`。
pub(super) fn spans(arc: &Arc, pie: bool) -> Vec<(i64, i64, i64)> {
    let mut out = Vec::new();
    let (width, height, sweep) = (arc.width, arc.height, i64::from(arc.sweep));
    if sweep == 0 || width == 0 || height == 0 || (width == 1 && height & 1 != 0) {
        return out;
    }
    let mut ellipse = Ellipse::new(arc);
    if sweep >= FULL || sweep <= -FULL {
        while ellipse.y > int(0) {
            let width = ellipse.step();
            let left = ellipse.left - ellipse.x;
            put(&mut out, ellipse.top - ellipse.y, left, left + width - int(1));
            let lower = ellipse.y + ellipse.dy != int(0) && (width > int(1) || ellipse.e != ellipse.xk);
            if lower {
                put(&mut out, ellipse.top + ellipse.y + ellipse.dy, left, left + width - int(1));
            }
        }
        return out;
    }
    let mut slice = Slice::new(arc, pie);
    while ellipse.y > int(0) {
        let width = ellipse.step();
        slice.first.step();
        slice.second.step();
        let from = ellipse.left - ellipse.x;
        let to = from + width - int(1);
        if ellipse.y >= slice.top.0 && ellipse.y <= slice.top.1 {
            let (mut left, mut right) = (from, to);
            if slice.first.upper && slice.first.x < right {
                right = slice.first.x;
            }
            if slice.second.upper && slice.second.x > left {
                left = slice.second.x;
            }
            parts(&mut out, ellipse.top - ellipse.y, slice.flip_top, (from, to), (left, right));
        }
        if ellipse.y >= slice.bottom.0 && ellipse.y <= slice.bottom.1 {
            let (mut left, mut right) = (from, to);
            if !slice.first.upper && slice.first.x > left {
                left = slice.first.x;
            }
            if !slice.second.upper && slice.second.x < right {
                right = slice.second.x;
            }
            parts(&mut out, ellipse.top + ellipse.y + ellipse.dy, slice.flip_bottom, (from, to), (left, right));
        }
    }
    out
}

/// 一行の扇の区間。裏返した行は、楕円の両端から二つの辺までの二つ。
fn parts(out: &mut Vec<(i64, i64, i64)>, y: Int, flipped: bool, (from, to): (Int, Int), (left, right): (Int, Int)) {
    if flipped {
        put(out, y, from, right);
        put(out, y, left, to);
    } else {
        put(out, y, left, right);
    }
}
