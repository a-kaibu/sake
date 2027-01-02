//! 弧を一画素ずつ歩く値と、八分円の切り替え。

use super::super::Arc;
use super::{Int, int};

/// 歩く途中の値。
#[derive(Clone, Copy)]
pub(super) struct Walk {
    pub(super) x: Int,
    pub(super) y: Int,
    pub(super) k1: Int,
    pub(super) k3: Int,
    pub(super) a: Int,
    pub(super) b: Int,
    pub(super) d: Int,
    pub(super) dx: Int,
    pub(super) dy: Int,
}

/// 弧の形で決まる歩き方の始めの値。
pub(super) fn walk(arc: &Arc) -> Walk {
    let (width, height) = (int(i64::from(arc.width)), int(i64::from(arc.height)));
    let odd = arc.width & 1 != 0;
    let zero = int(0);
    let mut walk = Walk { x: int(1), y: zero, k1: zero, k3: zero, a: zero, b: zero, d: zero, dx: int(1), dy: zero };
    if arc.width == arc.height {
        walk.k1 = int(-8);
        walk.k3 = int(-16);
        walk.b = int(12);
        walk.a = (width << 2) - int(12);
        walk.d = int(17) - (width << 1);
        if odd {
            walk.b -= int(4);
            walk.a += int(4);
            walk.d -= int(7);
        }
    } else if arc.width == 0 || arc.height == 0 {
        walk.a = -height;
        walk.d = int(-1);
    } else {
        let alpha = (width * width) << 2;
        let beta = (height * height) << 2;
        walk.k1 = beta << 1;
        walk.k3 = walk.k1 + (alpha << 1);
        walk.b = if odd { zero } else { -beta };
        walk.a = alpha * height;
        walk.d = walk.b - (walk.a >> 1) - (alpha >> 2);
        if odd {
            walk.d -= beta >> 2;
        }
        walk.a -= walk.b;
        // 始めの一歩 (d はいつも負)。
        walk.b -= walk.k1;
        walk.a += walk.k1;
        walk.d += walk.b;
        // 八分円の切り替え (b はいつも負)。
        walk.k1 = -walk.k1;
        walk.k3 = -walk.k3;
        walk.b = -walk.b;
        walk.d = walk.b - walk.a - walk.d;
        walk.a -= walk.b << 1;
    }
    if arc.width == 0 {
        walk.x = zero;
        walk.y = int(1);
    }
    walk
}

impl Walk {
    /// 二つ目の八分円に移る (`MIARCOCTANTSHIFT`)。
    pub(super) fn shift(&mut self, h: Int) {
        if self.a >= int(0) {
            return;
        }
        if self.y == h {
            self.d = int(-1);
            (self.a, self.b, self.k1) = (int(0), int(0), int(0));
        } else {
            self.dx = (self.k1 << 1) - self.k3;
            self.k1 = self.dx - self.k1;
            self.k3 = -self.k3;
            self.b = self.b + self.a - (self.k1 >> 1);
            self.d = self.b + ((-self.a) >> 1) - self.d + (self.k3 >> 3);
            self.a = if self.dx < int(0) { -((-self.dx) >> 1) - self.a } else { (self.dx >> 1) - self.a };
            self.dx = int(0);
            self.dy = int(1);
        }
    }

    pub(super) fn step(&mut self) {
        self.b -= self.k1;
        if self.d < int(0) {
            self.x += self.dx;
            self.y += self.dy;
            self.a += self.k1;
            self.d += self.b;
        } else {
            self.x += int(1);
            self.y += int(1);
            self.a += self.k3;
            self.d -= self.a;
        }
    }

    /// 真円の一歩 (`MIARCCIRCLESTEP`)。
    pub(super) fn round(&mut self) {
        self.b -= self.k1;
        self.x += int(1);
        if self.d < int(0) {
            self.a += self.k1;
            self.d += self.b;
        } else {
            self.y += int(1);
            self.a += self.k3;
            self.d -= self.a;
        }
    }
}
