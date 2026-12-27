//! 円形グラデーションの色の表と、画素から表の位置を引く計算。
//!
//! 中心と二つの半径の端を画素の座標へ移し、表の端を対角にした正方形をその平行四辺形へ移す行列の逆で、画素の真ん中を
//! 中心からの距離 (原点をずらした時は焦点からの二次方程式の解) に直す (guest/d2dradialfill.golden の全ての画素で確かめた)。

use sake_cpu::ieee::{self, IntWidth, Mode, Size};
use sake_cpu::f80::Rounding;
use sake_save::Save;

use super::table::Table;
use super::{CLAMP, LONGEST, Path, Ramp, Stop, distance};
use super::even::{Even, pixel};
use crate::blend::share;
use crate::brush::Look;
use crate::cover::moved;
use crate::form::count;
use crate::image::Pixel;
use crate::matrix::{Matrix, inverse, product};
use crate::paint::Canvas;
use crate::real::{Double, Real};
use crate::Refusal;

#[cfg(test)]
mod tests;

/// 焦点からの解がこれより大きければ、端の位置にする。二つの斜めの係数がこれ以上なら、足す順を変える。
const FOCAL_LIMIT: Real = Real::of(32768.0);

/// 焦点が内側にあると見る時に、半径の二乗から引く幅。
const INSIDE_MARGIN: Double = Double::exact(1e-6);

/// 32 ビットの符号付きの数に入らない初めの 24.8 の位置。
const PERIODIC_LIMIT: i64 = 0x8000_0000;

/// 繰り返しと折り返しの番号を、同じ色のまま小さくする周期 (一番長い表の二周)。
const PERIOD: i64 = 2 * 1024;

/// 円形グラデーションのブラシの値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Radial {
    /// 色の並び。
    pub stops: Vec<Stop>,
    /// 色を混ぜる空間 (D2D1_GAMMA)。
    pub gamma: u32,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    pub extend: u32,
    /// 楕円。
    pub circle: Circle,
}

/// 楕円の中心、原点のずれ、横と縦の半径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Circle {
    /// 中心。
    pub center: [Real; 2],
    /// 中心から原点 (焦点) へのずれ。
    pub offset: [Real; 2],
    /// 横と縦の半径。
    pub radius: [Real; 2],
}

/// ずらした原点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Focus {
    /// 表の座標の焦点。
    #[save(1)]
    at: [Real; 2],
    /// 端の半テクセル内側へ縮めた焦点。
    #[save(2)]
    inner: [Real; 2],
    /// 表の座標の半径。
    #[save(3)]
    radius: Real,
    /// 焦点が円の内側にあるか。
    #[save(4)]
    inside: bool,
}

/// 画素から表の位置への円形の歩き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Rings {
    /// 画素の座標から表の座標への行列。
    #[save(1)]
    matrix: Matrix,
    /// 行列の平行移動を、縦の項より先に足すか。
    #[save(2)]
    offset_first: bool,
    /// 表の半テクセル。
    #[save(3)]
    half: Real,
    /// ずらした原点。
    #[save(4)]
    focus: Option<Focus>,
}

/// 表の長さと歩き。
struct Walked {
    length: u32,
    rings: Rings,
}

/// 二つの数がどちらも有限か。
///
/// # 契約
/// - 後: どちらも無限大でも NaN でもなければ `true` @test(a_flat_ellipse_is_one_colour)
fn finite(values: &[Real]) -> bool {
    values.iter().all(|value| value.is_finite())
}

/// 無限大か。
///
/// # 契約
/// - 後: 大きさが無限大なら `true` @test(a_flat_ellipse_is_one_colour)
const fn infinite(value: Real) -> bool {
    !value.is_finite() && value.at_most(value)
}

/// 中心からの最も遠い端の画素の数 `length` と外の塗り方 `extend` の、色の表の長さ。
///
/// # 契約
/// - 後: 端の色を続けるなら切り捨てた数に 1 を足し、他は 1 以上にして、それ以上の 2 の冪で [`LONGEST`] まで。NaN は [`LONGEST`] @test(the_table_length_is_a_power_of_two_that_holds_the_radius)
fn texels(length: Real, extend: u32) -> u32 {
    let most = count(LONGEST);
    let span = if length.at_most(length) { length.larger(Real::ZERO).smaller(most) } else { most };
    let whole = span.floored().cast_unsigned();
    let wanted = if extend == CLAMP { whole.saturating_add(1) } else { whole.max(1) };
    wanted.min(LONGEST).next_power_of_two().min(LONGEST)
}

/// 楕円 `circle`、ブラシの変換 `brush`、描画先の行列 `target`、外の塗り方 `extend` の歩き。
///
/// # 契約
/// - 拒む: どこでも一色になる値 (半径が 0、有限でない値、つぶれた楕円、長さ 1 の表、逆の無い行列) は `None`
/// - 後: 表の長さと歩き @test(a_flat_ellipse_is_one_colour) @test(sake::guests d2dradialfill::the_default_host_matches_windows)
fn walk(circle: Circle, brush: Matrix, target: Matrix, extend: u32) -> Option<Walked> {
    let Circle { center: [x, y], offset: [ox, oy], radius: [rx, ry] } = circle;
    if rx.is_zero() || ry.is_zero() || !finite(&[x, y, ox, oy, rx, ry]) {
        return None;
    }
    let both = product(brush, target);
    let focus = [x + ox, y + oy];
    let [middle, right, below, origin] = [[x, y], [x + rx, y], [x, y + ry], focus].map(|point| moved(both, point));
    if ![middle, right, below].iter().all(|point| finite(point)) || !origin.iter().all(|value| value.at_most(*value)) {
        return None;
    }
    let length = texels(distance(middle, right).larger(distance(middle, below)).larger(distance(middle, origin)), extend);
    if length == 1 {
        return None;
    }
    let size = count(length);
    let side = count(if extend == CLAMP { length.saturating_sub(1) } else { length });
    let [m11, m12, m21, m22, dx, dy] = square(side, [middle, right, below]);
    let forward = [m11, m12, m21, m22, dx, dy];
    let mut matrix = inverse(forward)?;
    let determinant = m11 * m22 - m12 * m21;
    if extend == CLAMP && ox.is_zero() && oy.is_zero() && determinant.is_finite() {
        let [first, across, down, last, ..] = &mut matrix;
        if m12.is_zero() && m21.is_zero() {
            (*first, *last) = (Real::ONE / m11, Real::ONE / m22);
        } else if m11.is_zero() && m22.is_zero() {
            (*across, *down) = (Real::ONE / m21, Real::ONE / m12);
        }
    }
    let part = Real::ONE / size;
    let mut matrix = matrix.map(|value| value * part);
    let half = Real::HALF / size;
    let focus = (!ox.is_zero() || !oy.is_zero()).then(|| {
        let at = moved(product(target, matrix), moved(brush, focus));
        let shrink = Real::ONE - Real::HALF / side;
        let radius = side / size;
        let [u, v] = at;
        let inside = (Double::of(u * u + v * v)).below(Double::of(radius * radius) - INSIDE_MARGIN);
        Focus { at, inner: at.map(|value| value * shrink), radius, inside }
    });
    if focus.is_none() && extend == CLAMP && matrix.iter().any(|value| infinite(*value)) {
        matrix = [Real::ZERO; 6];
    }
    let [a, b, c, d, ..] = matrix;
    let opposed = |first: Real, second: Real| (first * second).below(Real::ZERO) && FOCAL_LIMIT.at_most(first.abs().larger(second.abs()));
    let offset_first = focus.is_none() || (opposed(a, c) && opposed(b, d));
    Some(Walked { length, rings: Rings { matrix, offset_first, half, focus } })
}

/// 一辺 `side` の正方形を、中心 `middle` と横の端 `right`、縦の端 `below` の平行四辺形へ移す行列。
///
/// # 契約
/// - 後: 原点を中心へ、(`side`, 0) を横の端へ、(0, `side`) を縦の端へ移す行列 (単精度の式の順) @test(sake::guests d2dradialfill::the_default_host_matches_windows)
fn square(side: Real, [[x0, y0], [x1, y1], [x2, y2]]: [[Real; 2]; 3]) -> Matrix {
    let area = side * side;
    let scale = Real::ONE / area;
    let edge = |from: Real, to: Real| (side * to - side * from) * scale;
    [edge(x0, x1), edge(y0, y1), edge(x0, x2), edge(y0, y2), (area * x0) * scale, (area * y0) * scale]
}

impl Rings {
    /// 画素の真ん中 (`x`, `y`) の、表の 0 から 1 の位置。
    ///
    /// # 契約
    /// - 後: 中心 (ずらした時は焦点) から端までの割合。半テクセルより手前は半テクセル @test(a_flat_ellipse_is_one_colour) @test(sake::guests d2dradialfill::the_default_host_matches_windows)
    fn reach(&self, [x, y]: [Real; 2]) -> Real {
        let [a, b, c, d, tx, ty] = self.matrix;
        let [px, py] = if self.offset_first { [a * x + (c * y + tx), b * x + (d * y + ty)] } else { [(a * x + c * y) + tx, (b * x + d * y) + ty] };
        let half = self.half;
        let Some(Focus { at: [ou, ov], inner: [iu, iv], radius, inside }) = self.focus else {
            let reach = (px * px + py * py).root();
            return if half.below(reach) { reach } else { half };
        };
        let (dx, dy) = (px - ou, py - ov);
        let cross = dx * ov + dy * -ou;
        let square = dx * dx + dy * dy;
        let under = (radius * radius) * square - cross * cross;
        let top = radius * square + radius * square;
        let bottom = (Real::of(4.0) * under).root() - ((ou * dx + ou * dx) + (ov * dy + ov * dy));
        let solved = top / bottom;
        let (ex, ey) = (px - iu, py - iv);
        if (ex * ex + ey * ey).below(half * half) {
            return half;
        }
        if under.below(Real::ZERO) {
            return Real::ONE - half;
        }
        if solved.below(half) {
            return if solved.below(Real::ZERO) && !inside { Real::ONE - half } else { half };
        }
        if FOCAL_LIMIT.below(solved) { Real::ONE } else { solved }
    }

    /// 画素 (`x`, `y`) の、表 `table` の色の番号と 256 段の重み。
    ///
    /// # 契約
    /// - 後: 位置から半テクセルを引いた 24.8 の固定小数点の整数の部分と小数の部分。番号は同じ色を指す小さい数 @test(a_flat_ellipse_is_one_colour) @test(sake::guests d2dradialfill::the_default_host_matches_windows)
    pub(super) fn place(&self, [x, y]: [u32; 2], table: Table) -> (i32, u8) {
        let reach = self.reach([count(x) + Real::HALF, count(y) + Real::HALF]);
        let at = whole((reach * count(table.length) - Real::HALF) * Real::of(256.0));
        let at = if table.extend != CLAMP && at >= PERIODIC_LIMIT { 0 } else { at };
        let [weight, ..] = at.to_le_bytes();
        let index = at >> 8;
        let near = if table.extend == CLAMP { index.clamp(-PERIOD, PERIOD) } else { index.rem_euclid(PERIOD) };
        // `near` は ±PERIOD の中なので、下の 4 バイトがそのまま値。
        let [first, second, third, fourth, ..] = near.to_le_bytes();
        (i32::from_le_bytes([first, second, third, fourth]), weight)
    }
}

/// `value` 以下の最大の 64 ビットの整数。
///
/// # 契約
/// - 後: 切り下げた整数。NaN は 0、入らない数は近い端 @test(the_floor_stays_at_the_ends)
fn whole(value: Real) -> i64 {
    let past = Real::of(9_223_372_036_854_775_808.0);
    if !value.at_most(value) {
        return 0;
    }
    if past.at_most(value) {
        return i64::MAX;
    }
    let down = Mode { rounding: Rounding::Down, ..Mode::NEAREST };
    ieee::to_int(Size::Single, u64::from(value.bits()), down, false, IntWidth::Qword).0.cast_signed()
}

impl Ramp {
    /// 円形グラデーションのブラシ `radial` で、`canvas` を塗る色。
    ///
    /// # 契約
    /// - 拒む: 位置の NaN と、作れない並びは `GradientPosition`
    /// - 後: 色の表と円形の歩き。一色になる値では、端の色を続けるなら最後の色、他は並びの全ての平均 @test(a_flat_ellipse_is_one_colour) @test(sake::guests d2dradialfill::the_default_host_matches_windows)
    pub fn radial(radial: Radial, look: &Look, canvas: &Canvas) -> Result<Ramp, Refusal> {
        let Radial { stops, gamma, extend, circle } = radial;
        let even = Even::prepared(stops, gamma)?;
        let opacity = share(look.opacity);
        let Some(Walked { length, rings }) = walk(circle, look.matrix, canvas.matrix, extend) else {
            let texels = if extend == CLAMP { vec![pixel(even.after, gamma)] } else { even.pieces(1, gamma) };
            return Ok(Ramp { texels, length: 1, extend, opacity, upright: false, path: Path::Radial(None) });
        };
        let texels: Vec<Pixel> = if extend == CLAMP {
            even.pieces(length.saturating_sub(1), gamma).into_iter().chain([pixel(even.after, gamma)]).collect()
        } else {
            even.pieces(length, gamma)
        };
        Ok(Ramp { texels, length, extend, opacity, upright: false, path: Path::Radial(Some(rings)) })
    }

    /// 円形のグラデーションか。
    ///
    /// # 契約
    /// - 後: 円形のブラシの色なら (一色になった物も) `true` @test(a_flat_ellipse_is_one_colour)
    #[must_use]
    pub(crate) const fn circular(&self) -> bool {
        matches!(self.path, Path::Radial(..))
    }
}
