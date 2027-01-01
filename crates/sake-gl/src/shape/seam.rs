//! 線の画素ごとのテクスチャの座標 (kikizake の opengl の tex-open-prim-line*・tex-open-more-line-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};

use crate::state::unit_coords;
use crate::number::{narrow, truncated};
use crate::shape::corner::{Corner, zip};
use crate::shape::grid::{Sub, Window, pixels};
use crate::texture::cloth::{Coords, Worn};

/// 線に沿った座標と、残る霧の割合。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    /// 初めの画素の、横・縦・割る数・霧。
    start: [f32; 4],
    /// 一画素あたりの違い。
    step: [f32; 4],
    /// 初めの画素の列か行。
    first: i64,
    /// 列か行の進む向き。
    turn: i64,
    /// 線の準備で残っていた上の画素への変わり方。
    up: [f32; 3],
    /// 霧が入っているか。
    fogged: bool,
}

impl Seam {
    /// 一画素あたりの座標の違い。線の準備はこれを文脈に残す。
    ///
    /// # 契約
    /// - 後: 横・縦・割る数の違い @test(seams_step_along_the_line)
    #[must_use]
    pub const fn slope(&self) -> [f32; 3] {
        let [s, t, q, _] = self.step;
        [s, t, q]
    }

    /// 見える範囲で切る前の端 `ends` の線。単位 `unit` のテクスチャの座標を使う。初めの画素の列か行が分かっていれば `first`。
    ///
    /// # 契約
    /// - 後: 端の座標に q / w の重みを掛け、窓の長さで割った違いで進む @test(seams_step_along_the_line)
    #[must_use]
    pub fn new([from, to]: &[Corner; 2], (window, unit): (&Window, usize), first: Option<i64>, fogged: bool, up: [f32; 3]) -> Seam {
        let ([x0, y0], [x1, y1]) = (window.place(from.clip), window.place(to.clip));
        let (a, b) = (window.spot(from.clip), window.spot(to.clip));
        let upright = b.y.past(a.y).saturating_abs() >= b.x.past(a.x).saturating_abs();
        let (begin, run, start, end) = if upright { (y0, y1 - y0, a.y, b.y) } else { (x0, x1 - x0, a.x, b.x) };
        let first = first.absent_with(Absent::Omitted, || i64::from(truncated(narrow(if upright { begin.ceil() - 1.0 } else { begin.floor() }))));
        let length = pixels(end.past(start));
        let before = pixels(Sub::center(first).past(start)) * if length < 0.0 { -1.0 } else { 1.0 };
        // 始まりの座標は窓の w だけを掛け、傾きはテクスチャの割る数も掛ける。割る数はどちらも w と掛ける。
        let values = |corner: &Corner| {
            let ([s, t, _, q], [.., w]) = (unit_coords(&corner.coords, unit), corner.clip);
            let inverse = if w == 0.0 { 0.0 } else { 1.0 / w };
            let weight = inverse * q;
            ([inverse * s, inverse * t, weight, corner.fog], [weight * s, weight * t, weight, corner.fog])
        };
        let ((begun, sloped_begun), (_, sloped_ended)) = (values(from), values(to));
        let inverse = 1.0 / length.abs();
        let step = zip(sloped_begun, sloped_ended, |from, to| (to - from) * inverse);
        Seam { start: zip(begun, step, |begun, step| begun + before * step), step, first, turn: if run < 0.0 { -1 } else { 1 }, up, fogged }
    }

    /// 初めの画素から `steps` だけ進んだ所。
    ///
    /// # 契約
    /// - 後: 初めの値に、進んだ数だけの違いを一度に足した値 @test(seams_step_along_the_line)
    #[must_use]
    pub(crate) fn along(&self, steps: i64) -> Worn {
        let mut values = self.start;
        for _ in 0..steps.max(0) {
            values = zip(values, self.step, |value, step| value + step);
        }
        for _ in steps.min(0)..0 {
            values = zip(values, self.step, |value, step| value - step);
        }
        let ([s, t, q, left], [ds, dt, dq, _]) = (values, self.step);
        Worn { coords: Coords { at: [s, t, q], across: [ds, dt, dq], up: self.up, direct: false }, left: self.fogged.then_some(left) }
    }

    /// 列か行 `at` の所。
    ///
    /// # 契約
    /// - 後: 初めの画素からの距離だけ進んだ所 @test(seams_step_along_the_line)
    #[must_use]
    pub fn at(&self, at: i64) -> Worn {
        self.along(at.saturating_sub(self.first).saturating_mul(self.turn))
    }
}

#[cfg(test)]
mod tests {
    use super::Seam;
    use crate::shape::corner::Corner;
    use crate::shape::grid::Window;
    use crate::state::{Area, Viewport};

    #[test]
    fn seams_step_along_the_line() {
        let window = Window::new(&Viewport { area: Area { x: 0, y: 0, width: 8, height: 8 }, depth: [0.0, 1.0] }, 8);
        let corner = |x: f32, y: f32, s: f32, fog: f32| Corner { clip: [x, y, 0.0, 1.0], color: [1.0; 4], eye: 0.0, fog, coords: [[s, 0.0, 9.0, 1.0]; 8], inner: [0.0; crate::shape::corner::PLANES], edge: true };
        // 列 4 から 8 へ。初めの画素の中心は端から半画素。
        let seam = Seam::new(&[corner(0.0, 0.0, 0.0, 0.0), corner(1.001, 0.0, 4.0, 1.0)], (&window, 0), None, true, [0.0, 2.0, 0.0]);
        assert_eq!([seam.at(4), seam.at(6)].map(|worn| (worn.coords.at, worn.coords.across, worn.left)), [([0.5, 0.0, 1.0], [1.0, 0.0, 0.0], Some(0.125)), ([2.5, 0.0, 1.0], [1.0, 0.0, 0.0], Some(0.625))]);
        // 下へ進む線は、違いの向きが逆になる。
        let down = Seam::new(&[corner(0.0, 0.0, 0.0, 0.0), corner(0.0, -1.001, 4.0, 1.0)], (&window, 0), Some(3), false, [0.0, 2.0, 0.0]);
        assert_eq!((down.at(1), down.at(1).coords.across, down.at(1).coords.up, down.at(1).left), (down.along(2), [1.0, 0.0, 0.0], [0.0, 2.0, 0.0], None));
        assert_eq!(down.at(3).coords.at, [0.5, 0.0, 1.0]);
    }
}
