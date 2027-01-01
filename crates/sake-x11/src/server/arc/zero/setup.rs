//! 弧を歩く前の準備 (`miZeroArcSetup` の、全周を特別に扱う方)。

use sake_raster::single::floor_i64;

use super::super::Arc;
use super::super::angle::{FULL, QUADRANT, exact_cosine, exact_sine};
use super::walk::{Walk, walk};
use super::{Int, int};

const OCTANT: i64 = 45 * 64;
/// 45 度の近くと見なす角度の幅。
const NEAR: i64 = 64;
/// 届かない座標。
const NOWHERE: i64 = 65536;

/// 描く四分円を切り替える座標と、切り替えた後の四分円の旗。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Switch {
    pub(super) x: Int,
    pub(super) y: Int,
    pub(super) mask: u8,
}

const OUT: Switch = Switch { x: int(NOWHERE), y: int(NOWHERE), mask: 0 };

/// 弧の中心と大きさ。
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub(super) x: Int,
    pub(super) y: Int,
    pub(super) x_far: Int,
    pub(super) y_far: Int,
    pub(super) w: Int,
    pub(super) h: Int,
}

pub(super) struct Setup {
    pub(super) walk: Walk,
    pub(super) frame: Frame,
    pub(super) mask: u8,
    pub(super) start: Switch,
    pub(super) alternate_start: Switch,
    pub(super) end: Switch,
    pub(super) alternate_end: Switch,
    /// 全周。
    pub(super) whole: bool,
}

/// 角度の欄から、反時計回りの始めと終わりの角度 (0 から一周未満)。
fn span(arc: &Arc) -> (i64, i64) {
    let (first, mut length) = (i64::from(arc.start), i64::from(arc.sweep));
    if first == 0 && length >= FULL {
        return (0, 0);
    }
    length = length.clamp(-FULL, FULL);
    let (start, end) = if length < 0 { (first.saturating_add(length), first) } else { (first, first.saturating_add(length)) };
    let turned = |angle: i64| {
        let reduced = angle.rem_euclid(FULL);
        // Xorg は負の角度の一周の倍数を一周にしてから割る。
        if angle < 0 && reduced == 0 { 0 } else { reduced }
    };
    (turned(start), turned(end))
}

/// 小数の大きさを切り捨てた値。
fn magnitude(value: f64) -> i64 {
    floor_i64(value.abs())
}

/// 角度の弧の上の位置。横に進む所は x、縦に進む所は y で表す。
fn mark(arc: &Arc, angle: i64, h: Int) -> Switch {
    let (width, height) = (f64::from(arc.width), f64::from(arc.height));
    let octant = angle.checked_div(OCTANT).unwrap_or(0);
    if arc.height == 0 || ((octant.saturating_add(1) & 2) != 0 && arc.width != 0) {
        Switch { x: int(magnitude(exact_cosine(angle) * f64::midpoint(width, 1.0))), y: int(-1), mask: 0 }
    } else {
        Switch { x: int(NOWHERE), y: h - int(magnitude(exact_sine(angle) * (height / 2.0))), mask: 0 }
    }
}

fn quadrant_bit(quadrant: i64) -> u8 {
    1_u8.checked_shl(sake_num::Clamped::clamped(quadrant)).unwrap_or(0)
}

/// `miZeroArcSetup` (全周を特別に扱う方)。`None` は何も描かない弧。
pub(super) fn setup(arc: &Arc) -> Setup {
    let (width, height) = (int(i64::from(arc.width)), int(i64::from(arc.height)));
    let frame = Frame {
        x: int(i64::from(arc.x)) + (width >> 1),
        y: int(i64::from(arc.y)),
        x_far: int(i64::from(arc.x)) + (width >> 1) + int(i64::from(arc.width & 1)),
        y_far: int(i64::from(arc.y)) + height,
        w: (width + int(1)) >> 1,
        h: height >> 1,
    };
    let mut setup = Setup { walk: walk(arc), frame, mask: 0, start: OUT, alternate_start: OUT, end: OUT, alternate_end: OUT, whole: false };
    let (start_angle, end_angle) = span(arc);
    if start_angle == end_angle && arc.sweep != 0 && arc.width != 0 && arc.height != 0 {
        setup.mask = 0xF;
        setup.whole = true;
        return setup;
    }
    let mut start = mark(arc, start_angle, frame.h);
    let mut end = mark(arc, end_angle, frame.h);
    let mut overlap = arc.sweep != 0 && end_angle <= start_angle;
    let mut mask = 0_u8;
    for quadrant in 0..4_i64 {
        let low = quadrant.saturating_mul(QUADRANT) <= end_angle;
        let high = quadrant.saturating_add(1).saturating_mul(QUADRANT) > start_angle;
        if if overlap { low || high } else { low && high } {
            mask |= quadrant_bit(quadrant);
        }
    }
    start.mask = mask;
    end.mask = mask;
    let first = start_angle.checked_div(OCTANT).unwrap_or(0) >> 1;
    let last = end_angle.checked_div(OCTANT).unwrap_or(0) >> 1;
    overlap = overlap && last == first;
    let same = start.x == end.x && start.y == end.y;
    let (ahead, behind) = (start.x > end.x || start.y > end.y, start.x < end.x || start.y < end.y);
    if !same || !overlap {
        if first & 1 != 0 {
            if !overlap {
                mask &= !quadrant_bit(first);
            }
            if ahead {
                end.mask &= !quadrant_bit(first);
            }
        } else {
            start.mask &= !quadrant_bit(first);
            if (behind || (same && last & 1 != 0)) && !overlap {
                end.mask &= !quadrant_bit(first);
            }
        }
        if last & 1 != 0 {
            end.mask &= !quadrant_bit(last);
            if (ahead || (same && first & 1 == 0)) && !overlap {
                start.mask &= !quadrant_bit(last);
            }
        } else {
            if !overlap {
                mask &= !quadrant_bit(last);
            }
            if behind {
                start.mask &= !quadrant_bit(last);
            }
        }
    }
    // 始めと終わりがどちらも 45 度の近くのとき。
    if start_angle != 0 && ((start.y < int(0)) != (end.y < int(0))) {
        let near = |angle: i64| {
            let past = angle.saturating_add(OCTANT).rem_euclid(OCTANT);
            !(NEAR..=OCTANT.saturating_sub(NEAR)).contains(&past)
        };
        if near(start_angle) && near(end_angle) {
            let half = f64::from(arc.height) / 2.0;
            if start.y < int(0) {
                if frame.h - int(magnitude(exact_sine(start_angle) * half)) == end.y {
                    start.mask = end.mask;
                }
            } else if frame.h - int(magnitude(exact_sine(end_angle) * half)) == start.y {
                end.mask = start.mask;
            }
        }
    }
    setup.mask = mask;
    if first & 1 != 0 {
        setup.start = start;
    } else {
        setup.end = start;
    }
    let before = |a: Switch, b: Switch| a.x < b.x || a.y < b.y;
    if last & 1 != 0 {
        setup.alternate_end = end;
        if before(setup.alternate_end, setup.end) {
            core::mem::swap(&mut setup.alternate_end, &mut setup.end);
        }
    } else {
        setup.alternate_start = end;
        if before(setup.alternate_start, setup.start) {
            core::mem::swap(&mut setup.alternate_start, &mut setup.start);
        }
    }
    if setup.start.x == int(0) || setup.start.y == int(0) {
        setup.mask = setup.start.mask;
        setup.start = setup.alternate_start;
    }
    if arc.width == 0 && arc.height == 1 {
        setup.mask |= setup.end.mask;
        setup.mask |= setup.mask << 1;
        setup.end.x = int(0);
        setup.end.mask = 0;
    }
    setup
}
