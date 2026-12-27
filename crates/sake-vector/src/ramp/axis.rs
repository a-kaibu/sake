//! グラデーションの軸と、画素から表の位置を引く係数。

use crate::cover::moved;
use crate::form::count;
use crate::matrix::Matrix;
use crate::picture::Walk;
use crate::Refusal;
use crate::real::Real;
use super::{BAND, CLAMP, Extent, LONGEST, OVERFLOW, Path, WEIGHTS, distance};

/// 行列 `matrix` で移した、色の変わる向きの線 (始めの点、終わりの点、長さ)。
///
/// # 契約
/// - 後: 終わりの点は、線に垂直な向きを移した向きに沿って直した点。垂直な向きがつぶれれば長さは `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn axis(matrix: Matrix, start: [Real; 2], end: [Real; 2]) -> ([Real; 2], [Real; 2], Option<Real>) {
    let ([left, top], [right, bottom]) = (start, end);
    let (from, mut to) = (moved(matrix, start), moved(matrix, end));
    let beside = moved(matrix, [left - (bottom - top), (right - left) + top]);
    let ([x, y], [far, low], [across, down]) = (from, to, beside);
    let (nx, ny) = (across - x, -(down - y));
    let size = (nx * nx + ny * ny).root();
    if !size.is_zero() && size.is_finite() {
        let unit = Real::ONE / size;
        let (nx, ny) = (nx * unit, ny * unit);
        let along = (low - y) * nx + (far - x) * ny;
        if !(along * along).is_zero() {
            to = [along * ny + x, along * nx + y];
        }
    }
    let length = Some(distance(from, to)).filter(|length| Real::ZERO.below(distance(from, beside)) && length.at_most(*length));
    (from, to, length)
}

/// 長さ `length` の線を塗る色の表の長さ。
///
/// # 契約
/// - 後: 線の画素の数 (端の色を続けるなら前と後の色の分を足す) 以上の 2 の冪で、[`LONGEST`] まで。長さが無ければ 1 @kani(d2d_ramp_lengths) @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[must_use]
pub fn table_length(length: Option<Real>, extend: u32) -> u32 {
    let Some(length) = length else { return 1 };
    let whole = length.larger(Real::ZERO).smaller(count(LONGEST)).floored().cast_unsigned();
    let wanted = if extend == CLAMP { whole.saturating_add(2) } else { whole.max(1) };
    wanted.min(LONGEST).next_power_of_two()
}

/// 線 `from` から `to` までの、表の位置 (0 から 1) の係数 (横、縦、原点)。
///
/// # 契約
/// - 拒む: 線の長さが無ければ `None`
/// - 後: 線の始めが表の初めの色の端、終わりが最後の色の端になる係数。線の長さが無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn coefficients([x, y]: [Real; 2], [far, low]: [Real; 2], length: u32, extend: u32) -> Option<[Real; 3]> {
    let (dx, dy) = (far - x, low - y);
    let square = dy * dy + dx * dx;
    if square.is_zero() || !square.at_most(square) {
        return None;
    }
    let edged = extend == CLAMP && length != 1;
    let (first, last) = if edged { (Real::ONE, count(length.saturating_sub(1))) } else { (Real::ZERO, count(length)) };
    let narrow = edged && length == 2;
    let unit = if narrow { Real::ONE / square.root() } else { (last - first) / square };
    let (across, down) = (dx * unit, dy * unit);
    let origin = if narrow && (dx.is_zero() || dy.is_zero()) { first - (down * y + across * x) } else { first - (dy * y + dx * x) * unit };
    let part = Real::ONE / count(length);
    Some([across * part, down * part, origin * part])
}

impl Path {
    /// 係数 `[across, down, origin]` の、長さ `length` の表の歩き。
    ///
    /// # 契約
    /// - 拒む: 位置が固定小数点に入らなければ `WideSampling`
    /// - 後: 縁が横と縦の向きの長方形で、横だけなら 16.16、縦だけなら [`BAND`] 行ごとに数え直して足し進めた 24.8、他は画素ごとの計算 @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dshape::the_default_host_matches_windows)
    pub(super) fn new([across, down, origin]: [Real; 3], (length, extend): (u32, u32), extent: Extent) -> Result<Path, Refusal> {
        let (Extent { upright, origin: [left, top], end: [right, bottom] }, size) = (extent, count(length));
        match (across.is_zero() || !upright, down.is_zero() || !upright) {
            (false, true) => Ok(Path::Across(Walk::new([left, right], across * size, origin * size - Real::HALF)?)),
            (true, false) => {
                let mut rows = Vec::new();
                let mut value = Real::ZERO;
                for row in top..bottom {
                    value = if row == top || row % BAND == 0 {
                        down * (count(top) + Real::HALF) + origin + down * count(row.wrapping_sub(top))
                    } else {
                        value + down
                    };
                    rows.push(fixed((value * size - Real::HALF) * WEIGHTS)?.nearest());
                }
                Ok(Path::Down(top, rows))
            }
            (true, true) | (false, false) => {
                let path = [across, down, origin];
                let falling = |along: Real, beside: Real| along.below(Real::ZERO) && beside.is_zero();
                let joined = !upright && extend == CLAMP && length == 2 && (falling(across, down) || falling(down, across));
                for corner in [[left, top], [right, top], [left, bottom], [right, bottom]] {
                    fixed(slope(path, corner, size) * WEIGHTS)?;
                }
                Ok(if joined { Path::Joined(path) } else { Path::Slope(path) })
            }
        }
    }
}

/// 32 ビットの整数に直せる数。
const fn fixed(value: Real) -> Result<Real, Refusal> {
    if value.abs().below(OVERFLOW) { Ok(value) } else { Err(Refusal::WideSampling) }
}

/// 斜めの歩き `path` の、画素 (`x`, `y`) の真ん中の表の位置。
///
/// # 契約
/// - 後: 色の真ん中を整数とした位置 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn slope([across, down, origin]: [Real; 3], [x, y]: [u32; 2], size: Real) -> Real {
    ((across * (count(x) + Real::HALF) + down * (count(y) + Real::HALF)) + origin) * size - Real::HALF
}
