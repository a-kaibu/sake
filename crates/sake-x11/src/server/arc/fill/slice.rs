//! 扇と弓形の二つの辺 (`miFillArcSliceSetup`)。

use core::num::Wrapping;

use sake_raster::single::floor_i64;

use super::super::Arc;
use super::super::angle::{FULL, HALF, QUADRANT, cosine, sine};

type Int = Wrapping<i64>;

const fn int(value: i64) -> Int {
    Wrapping(value)
}

/// 直角の三倍。
const THREE_QUARTERS: i64 = HALF + QUADRANT;
/// 届かない座標。
const FAR: i64 = 65536;

/// 扇の一つの辺を一行ずつ辿る値。
#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub(super) x: Int,
    /// 上の半分の辺。
    pub(super) upper: bool,
    stepx: Int,
    deltax: Int,
    e: Int,
    dy: Int,
    dx: Int,
}

impl Edge {
    const fn still(x: Int, upper: bool) -> Edge {
        Edge { x, upper, stepx: int(0), deltax: int(0), e: int(0), dy: int(0), dx: int(-1) }
    }

    /// `MIARCSLICESTEP`。
    pub(super) fn step(&mut self) {
        self.x -= self.stepx;
        self.e -= self.dx;
        if self.e <= int(0) {
            self.x -= self.deltax;
            self.e += self.dy;
        }
    }

    /// 傾き `dx / dy` と切片 `k` の辺 (`miGetArcEdge`)。`left` は右の画素から始める側。
    fn sloped(arc: &Arc, (k, dx, dy): (Int, Int, Int), (upper, left): (bool, bool)) -> Edge {
        let (width, height) = (int(i64::from(arc.width)), int(i64::from(arc.height)));
        let mut y = height >> 1;
        if arc.width & 1 == 0 {
            y += int(1);
        }
        if !upper {
            y = -y;
            if arc.height & 1 != 0 {
                y -= int(1);
            }
        }
        let quotient = |a: Int, b: Int| int(a.0.checked_div(b.0).unwrap_or(0));
        let xady = k + y * dx;
        let mut x = if xady <= int(0) { -(quotient(-xady, dy) + int(1)) } else { quotient(xady - int(1), dy) };
        let mut e = xady - x * dy;
        if (upper && dx < int(0)) || (!upper && dx > int(0)) {
            e = dy - e + int(1);
        }
        if left {
            x += int(1);
        }
        x += int(i64::from(arc.x)) + (width >> 1);
        let remainder = |a: Int, b: Int| int(a.0.checked_rem(b.0).unwrap_or(0));
        let (mut deltax, mut stepx, rest) = if dx > int(0) { (int(1), quotient(dx, dy), remainder(dx, dy)) } else { (int(-1), -quotient(-dx, dy), remainder(-dx, dy)) };
        if !upper {
            deltax = -deltax;
            stepx = -stepx;
        }
        Edge { x, upper, stepx, deltax, e, dy, dx: rest }
    }

    /// 中心から角度 `angle` の向きの扇の辺 (`miGetPieEdge`)。
    fn pie(arc: &Arc, angle: i64, (upper, left): (bool, bool)) -> Edge {
        let (mut dx, mut dy) = direction(arc, angle);
        if dy == int(0) {
            return Edge::still(int(if left { -FAR } else { FAR }), upper);
        }
        if dx == int(0) {
            let mut x = int(i64::from(arc.x)) + (int(i64::from(arc.width)) >> 1);
            if left && arc.width & 1 != 0 {
                x += int(1);
            } else if !left && arc.width & 1 == 0 {
                x -= int(1);
            }
            return Edge::still(x, upper);
        }
        if dy < int(0) {
            (dx, dy) = (-dx, -dy);
        }
        let mut k = if arc.height & 1 != 0 { dx } else { int(0) };
        if arc.width & 1 != 0 {
            k += dy;
        }
        Edge::sloped(arc, (k, dx << 1, dy << 1), (upper, left))
    }
}

/// 角度の向きの整数の比 (`miEllipseAngleToSlope`)。
fn direction(arc: &Arc, angle: i64) -> (Int, Int) {
    match angle {
        0 => (int(-1), int(0)),
        QUADRANT => (int(0), int(1)),
        HALF => (int(1), int(0)),
        THREE_QUARTERS => (int(0), int(-1)),
        _ => {
            let (x, y) = (cosine(angle) * f64::from(arc.width), sine(angle) * f64::from(arc.height));
            let scale = x.abs().max(y.abs());
            let ratio = |value: f64| {
                let found = int(floor_i64((value.abs() * 32768.0) / scale + 0.5));
                if value < 0.0 { -found } else { found }
            };
            (ratio(x), ratio(y))
        }
    }
}

/// 扇の辺と、辺を当てはめる行の範囲 (中心からの行)。
pub(super) struct Slice {
    pub(super) first: Edge,
    pub(super) second: Edge,
    pub(super) top: (Int, Int),
    pub(super) bottom: (Int, Int),
    pub(super) flip_top: bool,
    pub(super) flip_bottom: bool,
}

impl Slice {
    pub(super) fn new(arc: &Arc, pie: bool) -> Slice {
        let (mut start, sweep) = (i64::from(arc.start), i64::from(arc.sweep));
        let mut end = start;
        if sweep < 0 {
            start = start.saturating_add(sweep);
        } else {
            end = start.saturating_add(sweep);
        }
        let (start, end) = (start.rem_euclid(FULL), end.rem_euclid(FULL));
        let height = int(i64::from(arc.height));
        let half = height >> 1;
        let odd = int(i64::from(arc.height & 1));
        let mut slice = Slice {
            first: Edge::still(int(FAR), true),
            second: Edge::still(int(FAR), false),
            top: (int(0), half),
            bottom: (int(1) - odd, half - int(1)),
            flip_top: false,
            flip_bottom: false,
        };
        if pie {
            slice.pie(arc, (start, end));
        } else {
            slice.chord(arc, (start, end));
        }
        slice
    }

    fn pie(&mut self, arc: &Arc, (start, end): (i64, i64)) {
        let height = int(i64::from(arc.height));
        let (first_upper, second_upper) = (start < HALF, end <= HALF);
        if end == 0 || start == HALF {
            let upper = if end != 0 { second_upper } else { first_upper };
            self.top.0 = if upper { self.bottom.0 } else { height };
            self.bottom.0 = int(0);
        } else if start == 0 || end == HALF {
            self.top.0 = self.bottom.0;
            let upper = if start != 0 { first_upper } else { second_upper };
            self.bottom.0 = if upper { height } else { int(0) };
        } else if first_upper == second_upper {
            if end < start {
                self.flip_top = first_upper;
                self.flip_bottom = !first_upper;
            } else if first_upper {
                self.top.0 = int(1);
                self.bottom.0 = height;
            } else {
                self.bottom.0 = int(0);
                self.top.0 = height;
            }
        }
        self.first = Edge::pie(arc, start, (first_upper, !first_upper));
        self.second = Edge::pie(arc, end, (second_upper, second_upper));
    }

    /// 弓形は、二つの端を結ぶ弦の一本の辺で切る。
    fn chord(&mut self, arc: &Arc, (start, end): (i64, i64)) {
        let (half_width, half_height) = (f64::from(arc.width) / 2.0, f64::from(arc.height) / 2.0);
        let point = |angle: i64| match angle {
            0 => (half_width, 0.0, true),
            HALF => (-half_width, 0.0, true),
            QUADRANT => (0.0, half_height, true),
            THREE_QUARTERS => (0.0, -half_height, true),
            _ => (cosine(angle) * half_width, sine(angle) * half_height, false),
        };
        let (mut x1, mut y1, exact1) = point(start);
        let (mut x2, mut y2, exact2) = point(end);
        let (across, down) = (x2 - x1, y2 - y1);
        let odd_height = int(i64::from(arc.height & 1));
        if arc.height & 1 != 0 {
            y1 -= 0.5;
            y2 -= 0.5;
        }
        if arc.width & 1 != 0 {
            x1 += 0.5;
            x2 += 0.5;
        }
        let (leftward, upward) = (across < 0.0, down < 0.0);
        let (across, down) = (across.abs(), down.abs());
        let (dx, dy) = if exact1 && exact2 {
            (int(floor_i64(across * 2.0)), int(floor_i64(down * 2.0)))
        } else {
            let scale = across.max(down);
            (int(floor_i64((across * 32768.0) / scale + 0.5)), int(floor_i64((down * 32768.0) / scale + 0.5)))
        };
        let height = int(i64::from(arc.height));
        if dy == int(0) {
            if leftward {
                let y = int(floor_i64(y1 + 1.0));
                if y >= int(0) {
                    self.top.0 = y;
                    self.bottom.0 = height;
                } else {
                    self.bottom.1 = -y - odd_height;
                }
            } else {
                let y = int(floor_i64(y1));
                if y >= int(0) {
                    self.top.1 = y;
                } else {
                    self.top.0 = height;
                    self.bottom.0 = -y - odd_height;
                }
            }
            self.first = Edge::still(int(FAR), true);
            self.second = Edge::still(int(FAR), false);
        } else if dx == int(0) {
            if upward {
                x1 -= 1.0;
            }
            let x = -int(floor_i64(-x1)) + int(i64::from(arc.x)) + (int(i64::from(arc.width)) >> 1);
            self.first = Edge::still(x, upward);
            self.second = Edge::still(x, !upward);
        } else {
            // Xorg は左向きでも上向きでも傾きの符号を裏返す。
            let dx = if leftward == upward { dx } else { -dx };
            let float = |value: Int| f64::from(<i32 as sake_num::Clamped<i64>>::clamped(value.0));
            let k = (x1 + x2) * float(dy) - (y1 + y2) * float(dx);
            let k = -int(floor_i64(-(k / 2.0)));
            self.first = Edge::sloped(arc, (k, dx, dy), (upward, !upward));
            self.second = Edge::sloped(arc, (k, dx, dy), (!upward, !upward));
        }
    }
}
