//! 点が図形の塗る所にあるか (ID2D1Geometry::FillContainsPoint、guest/d2dcontains.golden)。
//!
//! 塗る所の中か、縁からの距離が許容値より小さければ中。Windows は曲線を許容値で線に分けてから調べるので、
//! 曲線の近くで分け方によって答えが変わりうる点は答えない。

use crate::figure::extent::composed;
use crate::figure::fence::Figure;
use crate::figure::{Contour, Piece, Point};
use crate::matrix::Matrix;
use crate::cover::moved;
use crate::real::Real;

/// 曲線一つを調べるときに分ける線の数。
const STEPS: u32 = 256;
/// 許容値に 0 を渡したときの許容値 (D2D1_DEFAULT_FLATTENING_TOLERANCE)。
const DEFAULT: f64 = 0.25;
/// 距離と許容値の差がこの割合より小さく、等しくないときは、Windows の丸めが分からない。
const HAIR: f64 = 1e-5;

/// 調べる点と、縁との最も近い距離の二乗、回る数。
struct Probe {
    at: [f64; 2],
    straight: f64,
    curved: f64,
    slack: f64,
    crossed: i32,
    turned: i32,
}

impl Probe {
    /// 線分を一つ調べる。回る数は点から右へ伸ばした半直線と交わる向き。
    fn segment(&mut self, from: [f64; 2], to: [f64; 2], curve: bool) {
        let [x, y] = self.at;
        let (along, down) = (to[0] - from[0], to[1] - from[1]);
        let length = along * along + down * down;
        let part = if length > 0.0 { (((x - from[0]) * along + (y - from[1]) * down) / length).clamp(0.0, 1.0) } else { 0.0 };
        let (across, high) = (from[0] + part * along - x, from[1] + part * down - y);
        let near = across * across + high * high;
        let best = if curve { &mut self.curved } else { &mut self.straight };
        *best = best.min(near);
        if (from[1] > y) != (to[1] > y) && from[0] + (y - from[1]) / down * along > x {
            self.crossed = self.crossed.saturating_add(1);
            self.turned = self.turned.saturating_add(if down > 0.0 { 1 } else { -1 });
        }
    }

    /// 塗る輪郭を一つ調べる。開いた輪郭も始めの点へ閉じる。
    fn contour(&mut self, contour: &Contour, place: impl Fn(Point) -> Option<[f64; 2]>) -> Option<()> {
        let start = place(contour.start)?;
        let mut from = start;
        for piece in &contour.pieces {
            match *piece {
                Piece::Line(to) => {
                    let to = place(to)?;
                    self.segment(from, to, false);
                    from = to;
                }
                Piece::Curve([first, second, to]) => {
                    let points = [from, place(first)?, place(second)?, place(to)?];
                    from = self.curve(points);
                }
            }
        }
        self.segment(from, start, false);
        Some(())
    }

    /// 三次の曲線を [`STEPS`] 本の線に分けて調べて、終わりの点を返す。
    fn curve(&mut self, [a, b, c, d]: [[f64; 2]; 4]) -> [f64; 2] {
        let bend = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| libm::hypot(p[0] - 2.0 * q[0] + r[0], p[1] - 2.0 * q[1] + r[1]);
        self.slack = self.slack.max(bend(a, b, c).max(bend(b, c, d)) / f64::from(STEPS * STEPS));
        let mut from = a;
        for step in 1..=STEPS {
            let t = f64::from(step) / f64::from(STEPS);
            let u = 1.0 - t;
            let on = |p: f64, q: f64, r: f64, s: f64| u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s;
            let to = [on(a[0], b[0], c[0], d[0]), on(a[1], b[1], c[1], d[1])];
            self.segment(from, to, true);
            from = to;
        }
        d
    }
}

fn wide(value: Real) -> Option<f64> {
    value.is_finite().then(|| f64::from(f32::from_bits(value.bits())))
}

/// `world` で移した図形の塗る所に、点 `at` があるか。許容値 `tolerance` は 0 なら 0.25。
///
/// # 契約
/// - 拒む: 有限でない値、負の許容値、曲線の分け方か丸めで答えが変わりうる点は `None`
/// - 後: 塗る所の中か、縁からの距離が許容値より小さければ `true` @test(sake_vector::figure::contains::tests) @test(sake::guests d2dcontains::the_default_host_matches_windows)
#[must_use]
pub fn contains(figure: &Figure, world: Matrix, at: Point, tolerance: Real) -> Option<bool> {
    let reach = match wide(tolerance)? {
        given if given > 0.0 => given,
        0.0 => DEFAULT,
        _ => return None,
    };
    let at = [wide(at[0])?, wide(at[1])?];
    let mut probe = Probe { at, straight: f64::INFINITY, curved: f64::INFINITY, slack: 0.0, crossed: 0, turned: 0 };
    for (outline, stages) in &figure.parts {
        let matrix = composed(stages, world);
        let place = |point: Point| {
            let [x, y] = moved(matrix, point);
            Some([wide(x)?, wide(y)?])
        };
        for contour in outline.contours.iter().filter(|contour| contour.filled) {
            probe.contour(contour, place)?;
        }
    }
    judged(&probe, figure, reach)
}

/// 調べた結果の答え。
fn judged(probe: &Probe, figure: &Figure, reach: f64) -> Option<bool> {
    let straight = probe.straight.sqrt();
    if straight != reach && (straight - reach).abs() <= reach * HAIR {
        return None;
    }
    if straight < reach {
        return Some(true);
    }
    let inside = match figure.rule {
        sake_geom::FillRule::Alternate => probe.crossed % 2 != 0,
        sake_geom::FillRule::Winding => probe.turned != 0,
    };
    let curved = probe.curved.sqrt();
    match inside {
        true if curved > probe.slack => Some(true),
        false if curved > 2.0 * reach + probe.slack => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
