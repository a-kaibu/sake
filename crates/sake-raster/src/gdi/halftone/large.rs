//! 元が 2304 画素を超える画像の、縦横の整数倍の拡大。Windows は元の色を調べて、一画素の複製か補間を選ぶ
//! (docs/measured/gdi32.md、guest/halfposition.golden・halfrows.golden・halftaps.golden)。

use super::{Picture, QUANTUM, SMALL, enlarge, picked};
use crate::geom::Size;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ordered::BTreeSet;

/// この画素の数を超える元は、6 行おきの色の数で選ぶ。
const SPARSE: usize = 16384;

/// 6 行おきに見た色がこの数に達すれば補間する。
const SPARSE_COLOURS: usize = 20;

/// 色を数えるときの鍵。赤と青が等しい色は、各成分の下位 2 ビットを落とす。
fn key(pixel: [u8; 3]) -> [u8; 3] {
    let [blue, _, red] = pixel;
    if blue == red { pixel.map(|channel| channel & 0xFC) } else { pixel }
}

/// 2304 画素を超える `source` を、Windows が補間して拡大するか (偽なら一画素を複製する)。
///
/// # 契約
/// - 前: `source` は 2304 画素を超える
/// - 後: 一色の元は、高さが幅で決まる最小の行数を超えて続けば偽 @test(a_plain_large_source_is_replicated)
/// - 後: 全ての画素が違う色の元は、高さが幅で決まる最小の行数を超えれば真 @test(a_large_source_of_distinct_colours_is_interpolated)
///
/// 篩型で絞らない: 画像はどれでも (色を数えるだけ)
pub(super) fn interpolates(source: &Picture) -> bool {
    let (width, height) = (source.width, source.height());
    let mut seen = BTreeSet::new();
    if width.saturating_mul(height) > SPARSE {
        for row in source.pixels.chunks(width.max(1)).step_by(6) {
            for &pixel in row {
                seen.insert(key(pixel));
                if seen.len() >= SPARSE_COLOURS {
                    return true;
                }
            }
        }
        return false;
    }
    let least = SMALL.checked_div(width).absent_default(Absent::DividedByZero).saturating_add(1);
    let spread = if height == least { 8 } else { 16 };
    let most = width.saturating_mul(least).checked_div(spread).absent_default(Absent::DividedByZero);
    let mut plain = 0_usize;
    for row in source.pixels.chunks(width.max(1)) {
        let (mut added, mut full) = (false, false);
        for &pixel in row {
            let colour = key(pixel);
            if seen.contains(&colour) {
                continue;
            }
            if seen.len() == most {
                full = true;
                break;
            }
            seen.insert(colour);
            added = true;
        }
        if !added {
            plain = plain.saturating_add(1);
        }
        if full {
            break;
        }
    }
    plain <= height.saturating_sub(least)
}

/// `source` の幅と高さを `factor` 倍した画像。
///
/// # 契約
/// - 前: `factor` の幅と高さは 2 から 8
/// - 後: 大きさは元の `factor` 倍 @test(large_enlargements_have_the_asked_size)
///
/// 篩型で絞らない: 画像はどれでも
pub(super) fn enlarged(source: &Picture, factor: Size<usize>) -> Picture {
    let (width, height) = (source.width.saturating_mul(factor.width), source.height().saturating_mul(factor.height));
    if !interpolates(source) {
        return picked(source, width, height);
    }
    if factor.width <= 5 && factor.height <= 5 { short_taps(source, factor) } else { long_taps(source, width, height) }
}

/// 中心と上下左右との差の和の 8 分の 1 を足した値。元の外は端の値。
fn sharp(source: &Picture, x: usize, y: i64) -> [u8; 3] {
    let last = (source.width.saturating_sub(1), source.height().saturating_sub(1));
    let row = |y: i64| usize::clamped(y.max(0)).min(last.1);
    let (here, left, right) = (row(y), x.saturating_sub(1), x.saturating_add(1).min(last.0));
    let centre = source.at(x, here);
    let around = [source.at(left, here), source.at(right, here), source.at(x, row(y.saturating_sub(1))), source.at(x, row(y.saturating_add(1)))];
    std::array::from_fn(|c| {
        let of = |pixel: [u8; 3]| i32::from(pixel.get(c).copied().absent_default(Absent::PastEnd));
        let difference = around.iter().fold(of(centre).saturating_mul(4), |total, &other| total.saturating_sub(of(other)));
        u8::clamped(of(centre).saturating_add(difference >> 3))
    })
}

/// 2 倍から 5 倍の軸の、位相ごとの (前, 現在, 次) の重み (和は 32)。
const fn phases(factor: usize) -> &'static [[u32; 3]] {
    match factor {
        2 => &[[8, 24, 0], [0, 24, 8]],
        3 => &[[12, 20, 0], [2, 28, 2], [0, 20, 12]],
        4 => &[[12, 20, 0], [6, 24, 2], [2, 24, 6], [0, 20, 12]],
        _ => &[[13, 19, 0], [6, 25, 1], [3, 26, 3], [1, 25, 6], [0, 19, 13]],
    }
}

/// 三つの画素を重み `weights` (和は 32) で混ぜて、最も近いバイトにする (半分は上)。
fn blended(pixels: [[u8; 3]; 3], weights: [u32; 3]) -> [u8; 3] {
    std::array::from_fn(|c| {
        let sum = pixels.iter().zip(weights).fold(16_u32, |total, (pixel, weight)| total.saturating_add(u32::from(pixel.get(c).copied().absent_default(Absent::PastEnd)).saturating_mul(weight)));
        u8::clamped(sum >> 5)
    })
}

/// 両軸とも 2 倍から 5 倍: 上下は元の外の行も鋭くし、縦、横の順に混ぜて軸ごとに丸める。
fn short_taps(source: &Picture, factor: Size<usize>) -> Picture {
    let (sw, sh) = (source.width, source.height());
    let (down, across) = (phases(factor.height), phases(factor.width));
    let mut rows = Vec::with_capacity(sw.saturating_mul(sh).saturating_mul(factor.height));
    for y in 0..sh {
        let at = i64::clamped(y);
        for &weights in down {
            rows.extend((0..sw).map(|x| blended([sharp(source, x, at.saturating_sub(1)), sharp(source, x, at), sharp(source, x, at.saturating_add(1))], weights)));
        }
    }
    let mut pixels = Vec::with_capacity(rows.len().saturating_mul(factor.width));
    for row in rows.chunks(sw.max(1)) {
        let of = |x: usize| row.get(x.min(sw.saturating_sub(1))).copied().absent_default(Absent::PastEnd);
        for x in 0..sw {
            pixels.extend(across.iter().map(|&weights| blended([of(x.saturating_sub(1)), of(x), of(x.saturating_add(1))], weights)));
        }
    }
    Picture { width: sw.saturating_mul(factor.width), pixels }
}

/// 一軸の出力の画素 `taps` を `of` から混ぜる (重みの和は 8192)。
fn weighed(taps: &[(usize, i64)], of: impl Fn(usize) -> [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|c| {
        let sum = taps.iter().fold(QUANTUM / 2, |total, &(at, weight)| total.saturating_add(i64::from(of(at).get(c).copied().absent_default(Absent::PastEnd)).saturating_mul(weight)));
        u8::clamped(sum / QUANTUM)
    })
}

/// どちらかの軸が 6 倍以上: 鋭くした画像を、横、縦の順に伸縮の核で均して軸ごとに丸める。
fn long_taps(source: &Picture, width: usize, height: usize) -> Picture {
    let (sw, sh) = (source.width, source.height());
    let sharpened: Vec<[u8; 3]> = (0..sh).flat_map(|y| (0..sw).map(move |x| (x, y))).map(|(x, y)| sharp(source, x, i64::clamped(y))).collect();
    let across = enlarge(sw, width);
    let rows: Vec<[u8; 3]> = sharpened.chunks(sw.max(1)).flat_map(|row| across.iter().map(move |taps| weighed(taps, |x| row.get(x).copied().absent_default(Absent::PastEnd)))).collect();
    let mut pixels = Vec::with_capacity(width.saturating_mul(height));
    for taps in enlarge(sh, height) {
        pixels.extend((0..width).map(|x| weighed(&taps, |y| rows.get(y.saturating_mul(width).saturating_add(x)).copied().absent_default(Absent::PastEnd))));
    }
    Picture { width, pixels }
}

#[cfg(test)]
mod tests;
