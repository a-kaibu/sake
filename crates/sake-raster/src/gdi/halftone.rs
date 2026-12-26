//! HALFTONE の伸縮 (StretchBlt・StretchDIBits) の計算。色は B・G・R の 3 バイトで、状態も OS も持たない。
//!
//! 実機で測った規則 (kikizake GDI.STRETCH.HALFTONE):
//! - 元の 2×2 の市松 (対角が同じで、二つの対角が違う) は、元が 2304 画素以下でどの軸の縮小も急でなければ先にならす (下の [`despeckle`])。
//! - 縮む軸は、重みの和が軸ごとに 8192 になる箱の平均に、隣の出力との差の鋭さを足す。伸びる軸と同じ大きさの軸は中央の一画素。
//! - 一方が伸びて他方が縮むときは、縮む軸を先に畳んでから両軸を鋭くし、そのあとで伸ばす。

use crate::geom::Size;
use sake_num::{Absent, Clamped, OrAbsent as _};

mod large;

/// 一軸の重みの和。
const QUANTUM: i64 = 8192;

/// 市松のならしと、伸びる軸のある伸縮が働く、元の画素の数の上限。
const SMALL: usize = 2304;

/// 一つの出力の位置に重なる、元の位置と重み。
type Taps = Vec<(usize, i64)>;

/// 元の画像 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// 一行の画素の数 (0 でない)。
    width: usize,
    /// 画素 (B・G・R)。長さは `width` の倍数。
    pixels: Vec<[u8; 3]>,
}

impl Picture {
    /// 幅 `width` の画素の並びから画像を作る。
    ///
    /// # 契約
    /// - 拒む: 幅が 0、画素が空、長さが幅の倍数でなければ `None`
    /// - 後: 高さは長さを幅で割った数 @test(pictures_refuse_uneven_rows)
    ///
    /// 篩型で絞らない: どの値でも受けて、外は拒む
    #[must_use]
    pub fn new(width: usize, pixels: Vec<[u8; 3]>) -> Option<Picture> {
        (!pixels.is_empty() && pixels.len().checked_rem(width) == Some(0)).then_some(Picture { width, pixels })
    }

    /// 一行の画素の数。
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// 行の数。
    #[must_use]
    pub fn height(&self) -> usize {
        self.pixels.len().checked_div(self.width).absent_default(Absent::DividedByZero)
    }

    /// 画素の並び (上の行から)。
    #[must_use]
    pub fn pixels(&self) -> &[[u8; 3]] {
        &self.pixels
    }

    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        y.checked_mul(self.width).and_then(|row| row.checked_add(x)).and_then(|i| self.pixels.get(i)).copied().absent_default(Absent::PastEnd)
    }

    /// 画像を `turned` の軸で裏返す。
    ///
    /// # 契約
    /// - 後: 大きさは同じで、裏返した軸の端から並ぶ @test(flipped_pictures_turn_over_each_axis)
    #[must_use]
    pub fn flipped(&self, turned: Turned) -> Picture {
        let height = self.height();
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for y in 0..height {
            let y = if turned.down { height.saturating_sub(1).saturating_sub(y) } else { y };
            for x in 0..self.width {
                let x = if turned.across { self.width.saturating_sub(1).saturating_sub(x) } else { x };
                pixels.push(self.at(x, y));
            }
        }
        Picture { width: self.width, pixels }
    }
}

/// 裏返す軸。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turned {
    /// 左右。
    pub across: bool,
    /// 上下。
    pub down: bool,
}

/// 伸縮した画像。元の画素が 2304 を超え、伸びる軸があるときは、縦横とも 2 から 8 の整数倍なら [`large::enlarged`]、他は `None` (測っていない)。
///
/// # 契約
/// - 拒む: 先の幅か高さが 0、または大きい元の、両軸が 2 から 8 の整数倍でない伸びる伸縮なら `None` @test(large_sources_are_refused_only_when_enlarging)
/// - 後: 大きさは頼んだもの @test(stretched_pictures_have_the_asked_size)
/// - 後: 一色の元は一色のまま @test(uniform_pictures_stay_uniform)
///
/// 篩型で絞らない: 大きさはどの値でも受けて、外は拒む
#[must_use]
pub fn stretched(source: &Picture, Size { width, height }: Size<usize>) -> Option<Picture> {
    if width == 0 || height == 0 {
        return None;
    }
    let (sw, sh) = (source.width, source.height());
    if (width > sw || height > sh) && sw.saturating_mul(sh) > SMALL {
        let factor = |to: usize, from: usize| (to.checked_rem(from) == Some(0)).then(|| to.checked_div(from)).flatten().filter(|n| (2..=8).contains(n));
        return Some(large::enlarged(source, Size { width: factor(width, sw)?, height: factor(height, sh)? }));
    }
    if (width > sw && sh > height) || (height > sh && sw > width) {
        return Some(mixed(source, width, height));
    }
    let soft = if steep(width, sw) || steep(height, sh) || sw.saturating_mul(sh) > SMALL { source.clone() } else { despeckle(source) };
    let (across, down) = (axis(sw, width), axis(sh, height));
    let (narrow, short) = (sw > width, sh > height);
    let pixels = if narrow && short { shrunk_both(&soft, &across, &down) } else { shrunk_one(&soft, &across, &down, narrow, short) };
    Some(Picture { width, pixels })
}

/// 軸の元 `source` 個から先 `to` 個への重み。
///
/// # 契約
/// - 後: 出力の位置ごとに重みの和は 8192 @test(axis_weights_sum_to_the_quantum)
/// - 後: 元の位置はどれも `source` より小さい @test(taps_stay_inside_the_source)
fn axis(source: usize, to: usize) -> Vec<Taps> {
    if source <= to {
        return (0..to).map(|o| vec![(centre(o, source, to), QUANTUM)]).collect();
    }
    (0..to).map(|o| shares(o, source, to)).collect()
}

/// 拡大と同じ大きさの軸で、出力 `o` が写す元の位置: ((2o+1)×元−1) ÷ (2×先)。
///
/// # 契約
/// - 後: `source` ≦ `to` で `o` < `to` なら `source` より小さい @kani(expanding_centres_stay_in_the_source)
fn centre(o: usize, source: usize, to: usize) -> usize {
    o.saturating_mul(2).saturating_add(1).saturating_mul(source).saturating_sub(1).checked_div(to.saturating_mul(2)).absent_default(Absent::DividedByZero)
}

/// 縮む軸の出力 `o` の重み: 覆う長さの累積を 8192 に切り分けた差。
fn shares(o: usize, source: usize, to: usize) -> Taps {
    let start = o.saturating_mul(source);
    let end = o.saturating_add(1).saturating_mul(source);
    // 元の位置 i の終わりまでに、この出力が覆う長さ。
    let covered = |i: usize| end.min(i.saturating_add(1).saturating_mul(to)).saturating_sub(start).min(source);
    let part = |i: usize| i64::clamped(covered(i)).saturating_mul(QUANTUM).checked_div(i64::clamped(source)).absent_default(Absent::DividedByZero);
    let first = start.checked_div(to).absent_default(Absent::DividedByZero);
    let last = end.saturating_add(to).saturating_sub(1).checked_div(to).absent_default(Absent::DividedByZero);
    (first..last)
        .filter_map(|i| {
            let before = i.checked_sub(1).map(part).absent(Absent::Empty, 0);
            let weight = part(i).saturating_sub(before);
            (weight != 0).then_some((i, weight))
        })
        .collect()
}

/// 2×2 の市松 (対角の 2 画素が同じで、二つの対角が違う) をならした画像。
///
/// 行か列の両隣も市松なら 4 画素を二色の平均にし、そうでなければ明るい方の対角の画素を周りに寄せる。
/// 端は折り返して読む。他の画素の読みはならす前の画像。
fn despeckle(source: &Picture) -> Picture {
    let (w, h) = (source.width, source.height());
    let mut out = source.clone();
    if w < 2 || h < 2 {
        return out;
    }
    let mirror = |v: i64, n: usize| -> usize {
        let n = i64::clamped(n);
        let folded = if v < 0 { v.saturating_neg() } else if v >= n { n.saturating_sub(1).saturating_mul(2).saturating_sub(v) } else { v };
        usize::clamped(folded.clamp(0, n.saturating_sub(1)))
    };
    let read = |x: i64, y: i64| source.at(mirror(x, w), mirror(y, h));
    let checker = |x: i64, y: i64| -> bool {
        let (a, b) = (read(x, y), read(x.saturating_add(1), y));
        let (c, d) = (read(x, y.saturating_add(1)), read(x.saturating_add(1), y.saturating_add(1)));
        x >= -1 && y >= -1 && a == d && b == c && a != b
    };
    for y in 0..h.saturating_sub(1) {
        for x in 0..w.saturating_sub(1) {
            let (px, py) = (i64::clamped(x), i64::clamped(y));
            if !checker(px, py) {
                continue;
            }
            let right = x.saturating_add(1);
            let below = y.saturating_add(1);
            // (画素, 外向きの向き, 主対角か)
            let members = [(x, y, 1_i64, 1_i64, true), (right, below, -1, -1, true), (right, y, -1, 1, false), (x, below, 1, -1, false)];
            let (first, second) = (read(px, py), read(px.saturating_add(1), py));
            let flat = (checker(px.saturating_sub(1), py) && checker(px.saturating_add(1), py)) || (checker(px, py.saturating_sub(1)) && checker(px, py.saturating_add(1)));
            if flat {
                let mean: [u8; 3] = std::array::from_fn(|c| {
                    let sum = u16::from(channel(first, c)).saturating_add(u16::from(channel(second, c))).saturating_add(1);
                    u8::clamped(sum >> 1)
                });
                for (mx, my, ..) in members {
                    out.set(mx, my, mean);
                }
                continue;
            }
            let brightness = [(0_usize, 4_i64), (1, 8), (2, 1)].iter().fold(0_i64, |total, &(c, weight)| {
                total.saturating_add(weight.saturating_mul(i64::from(channel(first, c)).saturating_sub(i64::from(channel(second, c)))))
            });
            for (mx, my, across, down, main) in members {
                if main == (brightness < 0) {
                    continue;
                }
                let (mxi, myi) = (i64::clamped(mx), i64::clamped(my));
                let around = [
                    read(mxi.saturating_add(across), myi),
                    read(mxi, myi.saturating_add(down)),
                    read(mxi.saturating_add(across.saturating_mul(2)), myi),
                    read(mxi, myi.saturating_add(down.saturating_mul(2))),
                ];
                let current = out.at(mx, my);
                let pulled: [u8; 3] = std::array::from_fn(|c| {
                    let start = i64::from(channel(current, c)).saturating_mul(12).saturating_add(8);
                    let sum = around.iter().fold(start, |total, &pixel| total.saturating_add(i64::from(channel(pixel, c))));
                    u8::clamped(sum >> 4)
                });
                out.set(mx, my, pulled);
            }
        }
    }
    out
}

fn channel(pixel: [u8; 3], c: usize) -> u8 {
    pixel.get(c).copied().absent_default(Absent::PastEnd)
}

impl Picture {
    fn set(&mut self, x: usize, y: usize, pixel: [u8; 3]) {
        let at = y.checked_mul(self.width).and_then(|row| row.checked_add(x));
        if let Some(slot) = at.and_then(|i| self.pixels.get_mut(i)) {
            *slot = pixel;
        }
    }
}

/// 三つの色の重み付きの和。
type Sum = [i64; 3];

fn add(total: Sum, value: Sum, weight: i64) -> Sum {
    std::array::from_fn(|c| {
        let (t, v) = (total.get(c).copied().absent_default(Absent::PastEnd), value.get(c).copied().absent_default(Absent::PastEnd));
        t.saturating_add(v.saturating_mul(weight))
    })
}

fn widened(pixel: [u8; 3]) -> Sum {
    pixel.map(i64::from)
}

/// 格子の (x, y) の値。格子の外は無し。
fn cell(grid: &[Sum], width: usize, x: usize, y: usize) -> Option<Sum> {
    if x >= width {
        return None;
    }
    grid.get(y.checked_mul(width)?.checked_add(x)?).copied()
}

/// `here` − `other`。
fn difference(here: Sum, other: Sum) -> Sum {
    std::array::from_fn(|c| here.get(c).copied().absent_default(Absent::PastEnd).saturating_sub(other.get(c).copied().absent_default(Absent::PastEnd)))
}

/// 上下左右の隣の出力との差の和を `shift` ビット下げて足した値。`across`・`down` は鋭くする軸。
fn sharpened(grid: &[Sum], width: usize, (x, y): (usize, usize), (across, down): (bool, bool), shift: u32) -> Sum {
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
fn shrunk_both(source: &Picture, across: &[Taps], down: &[Taps]) -> Vec<[u8; 3]> {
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
fn shrunk_one(source: &Picture, across: &[Taps], down: &[Taps], narrow: bool, short: bool) -> Vec<[u8; 3]> {
    let width = across.len();
    let sums = boxed(source, across, down);
    (0..down.len())
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|at| sharpened(&sums, width, at, (narrow, short), 2).map(|v| u8::clamped(v >> 26)))
        .collect()
}

/// 両軸の重みの積で足した値 (重みの和は 8192²)。
fn boxed(source: &Picture, across: &[Taps], down: &[Taps]) -> Vec<Sum> {
    down.iter()
        .flat_map(|ys| {
            across.iter().map(move |xs| {
                ys.iter().fold(Sum::default(), |total, &(y, wy)| xs.iter().fold(total, |total, &(x, wx)| add(total, widened(source.at(x, y)), wx.saturating_mul(wy))))
            })
        })
        .collect()
}

/// 軸の縮小が 2/3 以下に近い (3×先+2 ≦ 2×元) か。こうなる軸のある伸縮は、市松をならさない。
const fn steep(to: usize, from: usize) -> bool {
    to < from && to.saturating_mul(3).saturating_add(2) <= from.saturating_mul(2)
}

/// 一方の軸が伸びて他方が縮む伸縮。
fn mixed(source: &Picture, width: usize, height: usize) -> Picture {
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
fn sharpen_pass(grid: &[Sum], width: usize, height: usize, horizontal: bool) -> Vec<Sum> {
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
fn picked(source: &Picture, width: usize, height: usize) -> Picture {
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

/// 混在の伸縮の伸ばす軸の重み。同じ大きさは一画素、ちょうど 2 倍は線形補間、他は覆う面積で先の解像度にしてから
/// 左右対称の核で均す。
///
/// # 契約
/// - 後: 出力の位置ごとに重みの和は 8192 @test(enlarged_weights_sum_to_the_quantum)
fn enlarge(source: usize, to: usize) -> Vec<Taps> {
    if to == source {
        return (0..to).map(|i| vec![(i, QUANTUM)]).collect();
    }
    if to == source.saturating_mul(2) {
        return (0..to).map(|i| doubled(i, source, to)).collect();
    }
    smoothed(source, to)
}

/// ちょうど 2 倍の線形補間の重み (中央の位置を使い、半分は上に丸める)。
///
/// # 契約
/// - 後: 元の中の二つの位置に、和が 8192 の重み @kani(doubled_weights_sum_to_the_quantum)
fn doubled(i: usize, source: usize, to: usize) -> Taps {
    let den = i64::clamped(to).saturating_mul(2);
    let num = i64::clamped(i).saturating_mul(2).saturating_add(1).saturating_mul(i64::clamped(source)).saturating_sub(i64::clamped(to));
    let last = i64::clamped(source).saturating_sub(1);
    let clamped = num.clamp(0, last.saturating_mul(den));
    let low = clamped.checked_div(den).absent_default(Absent::DividedByZero);
    let rest = clamped.checked_rem(den).absent_default(Absent::DividedByZero);
    let near = QUANTUM.saturating_mul(2).saturating_mul(den.saturating_sub(rest)).saturating_add(den).checked_div(den.saturating_mul(2)).absent_default(Absent::DividedByZero);
    vec![(usize::clamped(low), near), (usize::clamped(low.saturating_add(1).min(last)), QUANTUM.saturating_sub(near))]
}

/// 核の値: 中央から `u` 画素で、x = 1−u を半画素の内側は 1/√2 乗、外側は √2 乗する。
fn kernel(u: f64) -> f64 {
    if u >= 1.0 {
        return 0.0;
    }
    let x = 1.0 - u;
    if libm::fabs(u - 0.5) < 1e-9 {
        return x;
    }
    libm::pow(x, if u < 0.5 { std::f64::consts::FRAC_1_SQRT_2 } else { std::f64::consts::SQRT_2 })
}

fn float(v: usize) -> f64 {
    f64::from(u32::clamped(v))
}

/// `v` 以上の最も小さい 0 から 8192 の整数。
fn ceiling(v: f64) -> i64 {
    let (mut low, mut high) = (0_u32, 8192_u32);
    while low < high {
        let middle = low.midpoint(high);
        if f64::from(middle) < v {
            low = middle.saturating_add(1);
        } else {
            high = middle;
        }
    }
    i64::from(low)
}

/// 面積の再抽出を対称な核で均した重み。累積の重みを切り上げて 8192 の分け前にする。
fn smoothed(source: usize, to: usize) -> Vec<Taps> {
    let ratio = float(to) / float(source);
    let reach = to.saturating_add(source).saturating_sub(1).checked_div(source).absent_default(Absent::DividedByZero).saturating_sub(1);
    let fir: Vec<f64> = (0..=reach).map(|k| kernel(float(k) / ratio)).collect();
    let total: f64 = fir.iter().enumerate().map(|(k, w)| if k == 0 { *w } else { 2.0 * w }).sum();
    // 先の画素ごとに下の元の画素と、その面積の割合。
    let cover: Vec<Vec<(usize, f64)>> = (0..to)
        .map(|x| {
            let low = float(x) / ratio;
            let high = float(x.saturating_add(1)) / ratio;
            (0..source)
                .filter_map(|j| {
                    let overlap = high.min(float(j.saturating_add(1))) - low.max(float(j));
                    (overlap > 0.0).then_some((j, overlap * ratio))
                })
                .collect()
        })
        .collect();
    let taps = fir.len().saturating_sub(1);
    (0..to)
        .map(|x| {
            let mut weights = sake_ordered::BTreeMap::<usize, f64>::new();
            let first = i64::clamped(taps).saturating_neg();
            for k in first..=i64::clamped(taps) {
                let weight = fir.get(usize::clamped(k.saturating_abs())).copied().absent_default(Absent::PastEnd) / total;
                if weight == 0.0 {
                    continue;
                }
                let at = usize::clamped(i64::clamped(x).saturating_add(k).clamp(0, i64::clamped(to).saturating_sub(1)));
                for &(j, share) in cover.get(at).map(Vec::as_slice).absent(Absent::PastEnd, &[][..]) {
                    *weights.entry(j).or_insert(0.0) += weight * share;
                }
            }
            let count = weights.len();
            let mut sum = 0.0;
            let mut before = 0;
            weights
                .into_iter()
                .enumerate()
                .map(|(index, (j, value))| {
                    sum += value * 8192.0;
                    let cumulative = if index.saturating_add(1) == count { QUANTUM } else { ceiling(sum - 1e-7) };
                    let share = cumulative.saturating_sub(before);
                    before = cumulative;
                    (j, share)
                })
                .collect()
        })
        .collect()
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
