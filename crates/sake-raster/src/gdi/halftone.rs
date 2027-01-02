//! HALFTONE の伸縮 (StretchBlt・StretchDIBits) の計算。色は B・G・R の 3 バイトで、状態も OS も持たない。
//!
//! 実機で測った規則 (kikizake GDI.STRETCH.HALFTONE):
//! - 元の 2×2 の市松 (対角が同じで、二つの対角が違う) は、元が 2304 画素以下でどの軸の縮小も急でなければ先にならす (下の [`despeckle`])。
//! - 縮む軸は、重みの和が軸ごとに 8192 になる箱の平均に、隣の出力との差の鋭さを足す。伸びる軸と同じ大きさの軸は中央の一画素。
//! - 一方が伸びて他方が縮むときは、縮む軸を先に畳んでから両軸を鋭くし、そのあとで伸ばす。

mod enlarge;

use self::enlarge::enlarge;
#[cfg(kani)]
use self::enlarge::doubled;

mod shrink;

use self::shrink::{shrunk_both, shrunk_one, steep, mixed, picked};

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

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
#[cfg(test)] mod probe_tmp;
