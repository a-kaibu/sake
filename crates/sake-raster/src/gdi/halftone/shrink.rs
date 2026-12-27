//! 縮める向きの混ぜと、輪郭の強調。

use super::*;

/// 三つの色の重み付きの和。
pub(super) type Sum = [i64; 3];

pub(super) fn add(total: Sum, value: Sum, weight: i64) -> Sum {
    std::array::from_fn(|c| {
        let (t, v) = (total.get(c).copied().absent_default(Absent::PastEnd), value.get(c).copied().absent_default(Absent::PastEnd));
        t.saturating_add(v.saturating_mul(weight))
    })
}

pub(super) fn widened(pixel: [u8; 3]) -> Sum {
    pixel.map(i64::from)
}

/// 格子の (x, y) の値。格子の外は無し。
pub(super) fn cell(grid: &[Sum], width: usize, x: usize, y: usize) -> Option<Sum> {
    if x >= width {
        return None;
    }
    grid.get(y.checked_mul(width)?.checked_add(x)?).copied()
}

/// `here` − `other`。
pub(super) fn difference(here: Sum, other: Sum) -> Sum {
    std::array::from_fn(|c| here.get(c).copied().absent_default(Absent::PastEnd).saturating_sub(other.get(c).copied().absent_default(Absent::PastEnd)))
}

/// 上下左右の隣の出力との差の和を `shift` ビット下げて足した値。`across`・`down` は鋭くする軸。
pub(super) fn sharpened(grid: &[Sum], width: usize, (x, y): (usize, usize), (across, down): (bool, bool), shift: u32) -> Sum {
    let here = cell(grid, width, x, y).absent_default(Absent::PastEnd);
    let mut differences = Sum::default();
    let beside = [x.checked_sub(1).map(|x| (x, y)), x.checked_add(1).map(|x| (x, y))];
    let above = [y.checked_sub(1).map(|y| (x, y)), y.checked_add(1).map(|y| (x, y))];
    for (neighbors, sharpen) in [(beside, across), (above, down)] {
        if !sharpen {
            continue;
        }
        for (nx, ny) in neighbors.into_iter().flatten() {
            if let Some(other) = cell(grid, width, nx, ny) {
                differences = add(differences, difference(here, other), 1);
            }
        }
    }
    std::array::from_fn(|c| {
        let of = |sum: Sum| sum.get(c).copied().absent_default(Absent::PastEnd);
        of(here).saturating_add(of(differences) >> shift)
    })
}

/// 両軸が縮むとき: 横の箱の平均を最も近いバイトにし、縦の箱を足してから四つの隣の鋭さを足す。
pub(super) fn shrunk_both(source: &Picture, across: &[Taps], down: &[Taps]) -> Vec<[u8; 3]> {
    let width = across.len();
    let rows: Vec<Sum> = (0..source.height())
        .flat_map(|y| {
            across.iter().map(move |taps| {
                let sum = taps.iter().fold(Sum::default(), |total, &(x, weight)| add(total, widened(source.at(x, y)), weight));
                sum.map(|v| (v.saturating_add(1 << 12) >> 13).clamp(0, 255))
            })
        })
        .collect();
    let columns: Vec<Sum> = down
        .iter()
        .flat_map(|taps| {
            let rows = &rows;
            (0..width).map(move |x| taps.iter().fold(Sum::default(), |total, &(y, weight)| add(total, cell(rows, width, x, y).absent_default(Absent::PastEnd), weight)))
        })
        .collect();
    (0..down.len())
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|at| sharpened(&columns, width, at, (true, true), 3).map(|v| u8::clamped(v >> 13)))
        .collect()
}

/// 縮む軸が一つ以下のとき: 重みの積で足し、縮む軸だけ隣の鋭さを足して切り捨てる。
pub(super) fn shrunk_one(source: &Picture, across: &[Taps], down: &[Taps], narrow: bool, short: bool) -> Vec<[u8; 3]> {
    let width = across.len();
    let sums = boxed(source, across, down);
    (0..down.len())
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|at| sharpened(&sums, width, at, (narrow, short), 2).map(|v| u8::clamped(v >> 26)))
        .collect()
}

/// 両軸の重みの積で足した値 (重みの和は 8192²)。
pub(super) fn boxed(source: &Picture, across: &[Taps], down: &[Taps]) -> Vec<Sum> {
    down.iter()
        .flat_map(|ys| {
            across.iter().map(move |xs| {
                ys.iter().fold(Sum::default(), |total, &(y, wy)| xs.iter().fold(total, |total, &(x, wx)| add(total, widened(source.at(x, y)), wx.saturating_mul(wy))))
            })
        })
        .collect()
}

/// 軸の縮小が 2/3 以下に近い (3×先+2 ≦ 2×元) か。こうなる軸のある伸縮は、市松をならさない。
pub(super) const fn steep(to: usize, from: usize) -> bool {
    to < from && to.saturating_mul(3).saturating_add(2) <= from.saturating_mul(2)
}

/// 一方の軸が伸びて他方が縮む伸縮。
pub(super) fn mixed(source: &Picture, width: usize, height: usize) -> Picture {
    let (sw, sh) = (source.width, source.height());
    // 半分より強い縮小だけ、ならしを省いて縮む軸を畳む。
    let halved = (width > sw && height.saturating_mul(2) < sh) || (height > sh && width.saturating_mul(2) < sw);
    let cap = steep(height, sh) || steep(width, sw);
    if !(halved || cap || width.saturating_mul(height) < sw.saturating_mul(sh)) {
        return picked(&despeckle(source), width, height);
    }
    let sampled_width = sw.min(width);
    let sampled_height = sh.min(height);
    let soft = if halved || cap { source.clone() } else { despeckle(source) };
    let reduced = boxed(&soft, &axis(sw, sampled_width), &axis(sh, sampled_height));
    let narrow = width < sw;
    let mut grid = reduced;
    for horizontal in [narrow, !narrow] {
        grid = sharpen_pass(&grid, sampled_width, sampled_height, horizontal);
    }
    let q2 = QUANTUM.saturating_mul(QUANTUM);
    let bytes: Vec<Sum> = grid.iter().map(|sum| sum.map(|v| v.checked_div(q2).absent_default(Absent::DividedByZero))).collect();
    let (xs, ys) = (enlarge(sampled_width, width), enlarge(sampled_height, height));
    let pixels = ys
        .iter()
        .flat_map(|ys| {
            let bytes = &bytes;
            xs.iter().map(move |xs| {
                let sum = ys.iter().fold(Sum::default(), |total, &(y, wy)| {
                    xs.iter().fold(total, |total, &(x, wx)| add(total, cell(bytes, sampled_width, x, y).absent_default(Absent::PastEnd), wx.saturating_mul(wy)))
                });
                sum.map(|v| u8::clamped(v.saturating_add(1 << 25) >> 26))
            })
        })
        .collect();
    Picture { width, pixels }
}

/// 一軸の鋭さ (端は自分を隣とする): (6v−左−右) ÷ 4 をバイトに丸め、次の段のために 8192² 倍に戻す。
pub(super) fn sharpen_pass(grid: &[Sum], width: usize, height: usize, horizontal: bool) -> Vec<Sum> {
    let q2 = QUANTUM.saturating_mul(QUANTUM);
    let last_x = width.saturating_sub(1);
    let last_y = height.saturating_sub(1);
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (before, after) = if horizontal {
                ((x.saturating_sub(1), y), (x.saturating_add(1).min(last_x), y))
            } else {
                ((x, y.saturating_sub(1)), (x, y.saturating_add(1).min(last_y)))
            };
            let value = cell(grid, width, x, y).absent_default(Absent::PastEnd);
            let left = cell(grid, width, before.0, before.1).absent_default(Absent::PastEnd);
            let right = cell(grid, width, after.0, after.1).absent_default(Absent::PastEnd);
            std::array::from_fn(|c| {
                let of = |sum: Sum| sum.get(c).copied().absent_default(Absent::PastEnd);
                let v = of(value).saturating_mul(6).saturating_sub(of(left)).saturating_sub(of(right)) >> 28;
                v.clamp(0, 255).saturating_mul(q2)
            })
        })
        .collect()
}

/// 弱い混在の伸縮: 一画素を選ぶ。伸びる軸は中央、縮む軸は覆う範囲の右端の手前の中央。
pub(super) fn picked(source: &Picture, width: usize, height: usize) -> Picture {
    let (sw, sh) = (source.width, source.height());
    let at = |o: usize, from: usize, to: usize| {
        let index = if to > from {
            centre(o, from, to)
        } else {
            o.saturating_add(1).saturating_mul(2).saturating_mul(from).saturating_sub(to).checked_div(to.saturating_mul(2)).absent_default(Absent::DividedByZero)
        };
        index.min(from.saturating_sub(1))
    };
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| source.at(at(x, sw, width), at(y, sh, height))).collect();
    Picture { width, pixels }
}
