//! アイコンを別の大きさの画像の並びへ足すときの伸縮の計算。色の画素は B・G・R・上の 8 ビットの 4 バイトで、4 本とも同じに扱う。
//!
//! 日本語版の Windows 実機 (guest/iconsize.golden) で測った規則:
//! - 先の幅か高さが 1、または元が先の 2 倍より大きい軸があれば、画素の中央を選ぶ。
//! - 元が両軸とも先のちょうど 2 倍なら、2×2 の平均 (切り捨て)。
//! - 他は、下の行から数える端を合わせた双線形。位置は 1/65536 で切り捨てた歩みで進む。各行を横に混ぜてから縦に混ぜる。縦の位置が
//!   ちょうど行の上なら横は `(左 × (65536 − f) + 右 × f) >> 16`、他は二つの項を別々に切り捨てて足す。縦は前者の形で混ぜる。
//! - マスクは、伸びる軸は画素の中央を選び、縮む軸は畳まれる画素のどれかが透けなければ透けない。

use crate::geom::Size;
use sake_num::{Absent, Clamped, OrAbsent as _};

/// 画素 (B・G・R・上の 8 ビット)。
pub type Pixel = [u8; 4];

/// 一つの軸の、元と先の画素の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Along {
    /// 元の画素の数。
    pub source: usize,
    /// 先の画素の数。
    pub to: usize,
}

/// 出力の位置 `o` が中央で写す元の位置: (2o+1)×元 ÷ (2×先)。
///
/// # 契約
/// - 後: `o` < `to` なら `source` より小さい @kani(centred_positions_stay_in_the_source)
///
/// 篩型で絞らない: どの値でも受ける (先が 0 なら 0)
#[must_use]
pub fn centred(o: usize, Along { source, to }: Along) -> usize {
    o.saturating_mul(2).saturating_add(1).saturating_mul(source).checked_div(to.saturating_mul(2)).absent_default(Absent::DividedByZero)
}

fn at(pixels: &[Pixel], width: usize, x: usize, y: usize) -> Pixel {
    y.checked_mul(width).and_then(|row| row.checked_add(x)).and_then(|i| pixels.get(i)).copied().absent_default(Absent::PastEnd)
}

/// 縮む軸で元の位置 `i` が畳まれる先の位置: (i×先 + (元−1)/2) ÷ 元。
///
/// # 契約
/// - 後: 先の外になる元の位置は落ちる (値が `to` 以上) @test(folded_positions_match_the_measured_rows)
///
/// 篩型で絞らない: どの値でも受ける (元が 0 なら 0)
#[must_use]
pub fn folded(i: usize, Along { source, to }: Along) -> usize {
    i.saturating_mul(to).saturating_add(source.saturating_sub(1) / 2).checked_div(source).absent_default(Absent::DividedByZero)
}

/// 軸の先の位置 `o` に写す元の位置。
fn sources(o: usize, axis: Along) -> Vec<usize> {
    let Along { source, to } = axis;
    if to >= source {
        return vec![centred(o, axis)];
    }
    let mut found = Vec::new();
    for i in 0..source {
        if folded(i, axis) == o {
            found.push(i);
        }
    }
    found
}

/// マスクの `rows` の行の `columns` の列の画素が全て透けるか。
fn all_clear(pixels: &[bool], width: usize, rows: &[usize], columns: &[usize]) -> bool {
    let mut clear = true;
    for &row in rows {
        for &column in columns {
            clear &= pixels.get(row.saturating_mul(width).saturating_add(column)).copied().absent(Absent::PastEnd, true);
        }
    }
    clear
}

/// マスクを `from` の大きさから `to` の大きさにする。`true` は透ける画素。伸びる軸は画素の中央を選び、縮む軸は畳まれる画素のどれかが
/// 透けなければ透けない。
///
/// # 契約
/// - 後: 大きさは `to` の画素の数 @test(fitted_pictures_have_the_asked_size)
///
/// 篩型で絞らない: 大きさはどの値でも受ける
#[must_use]
pub fn masked(pixels: &[bool], from: Size<usize>, to: Size<usize>) -> Vec<bool> {
    let mut out = Vec::with_capacity(to.width.saturating_mul(to.height));
    for y in 0..to.height {
        let rows = sources(y, Along { source: from.height, to: to.height });
        for x in 0..to.width {
            out.push(all_clear(pixels, from.width, &rows, &sources(x, Along { source: from.width, to: to.width })));
        }
    }
    out
}

/// 画素の中央を選んで `from` の大きさの画像を `to` の大きさにする。
///
/// # 契約
/// - 後: 大きさは `to` の画素の数 @test(fitted_pictures_have_the_asked_size)
///
/// 篩型で絞らない: 大きさはどの値でも受ける
fn picked(pixels: &[Pixel], from: Size<usize>, to: Size<usize>) -> Vec<Pixel> {
    let mut out = Vec::with_capacity(to.width.saturating_mul(to.height));
    for y in 0..to.height {
        let row = centred(y, Along { source: from.height, to: to.height }).saturating_mul(from.width);
        for x in 0..to.width {
            out.extend(pixels.get(row.saturating_add(centred(x, Along { source: from.width, to: to.width }))).copied());
        }
    }
    out
}

/// 1/65536 の位置 `f` で `a` と `b` を混ぜる。`apart` なら二つの項を別々に切り捨てる。
///
/// # 契約
/// - 後: `f` ≦ 65535 なら `a` と `b` の大きい方を超えない @kani(blends_never_overshoot)
///
/// 篩型で絞らない: どの値でも受ける
fn blend(a: u8, b: u8, f: u32, apart: bool) -> u8 {
    let left = u32::from(a).saturating_mul(65536u32.saturating_sub(f));
    let right = u32::from(b).saturating_mul(f);
    let sum = if apart { (left >> 16).saturating_add(right >> 16) } else { left.saturating_add(right) >> 16 };
    u8::clamped(sum)
}

/// 端を合わせた軸の出力 `o` の二つの元の位置と、後ろの重み (1/65536)。
///
/// # 契約
/// - 後: `o` < `to` なら二つとも `source` より小さい @test(aligned_positions_stay_in_the_source)
///
/// 篩型で絞らない: どの値でも受ける
fn aligned(o: usize, source: usize, to: usize) -> (usize, usize, u32) {
    let last = source.saturating_sub(1);
    let step = u64::clamped(last).saturating_mul(65536).checked_div(u64::clamped(to.saturating_sub(1))).absent_default(Absent::DividedByZero);
    let position = u64::clamped(o).saturating_mul(step);
    let first = usize::clamped(position >> 16).min(last);
    (first, first.saturating_add(1).min(last), u32::clamped(position & 0xffff))
}

/// 端を合わせた双線形。
fn smoothed(pixels: &[Pixel], from: Size<usize>, to: Size<usize>) -> Vec<Pixel> {
    // 下の行から数えた行 `y` の画素。
    let row = |x: usize, y: usize| at(pixels, from.width, x, from.height.saturating_sub(1).saturating_sub(y));
    let mut out = Vec::with_capacity(to.width.saturating_mul(to.height));
    for y in 0..to.height {
        let (low, high, down) = aligned(to.height.saturating_sub(1).saturating_sub(y), from.height, to.height);
        for x in 0..to.width {
            let (left, right, across) = aligned(x, from.width, to.width);
            let along = |y: usize| {
                let (a, b) = (row(left, y), row(right, y));
                std::array::from_fn::<u8, 4, _>(|c| blend(a.get(c).copied().absent_default(Absent::PastEnd), b.get(c).copied().absent_default(Absent::PastEnd), across, down != 0))
            };
            let (a, b) = (along(low), along(high));
            out.push(std::array::from_fn(|c| blend(a.get(c).copied().absent_default(Absent::PastEnd), b.get(c).copied().absent_default(Absent::PastEnd), down, false)));
        }
    }
    out
}

/// ちょうど半分への 2×2 の平均。
fn halved(pixels: &[Pixel], width: usize, to: Size<usize>) -> Vec<Pixel> {
    let mut out = Vec::with_capacity(to.width.saturating_mul(to.height));
    for y in 0..to.height {
        for x in 0..to.width {
            let (left, top) = (x.saturating_mul(2), y.saturating_mul(2));
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| at(pixels, width, left.saturating_add(dx), top.saturating_add(dy)));
            out.push(std::array::from_fn(|c| u8::clamped(four.iter().map(|p| u32::from(p.get(c).copied().absent_default(Absent::PastEnd))).fold(0u32, u32::saturating_add) >> 2)));
        }
    }
    out
}

/// アイコンの色の面 (`from` の大きさ、上の行から) を `to` の大きさにする。
///
/// # 契約
/// - 後: 大きさは `to` の画素の数 @test(fitted_pictures_have_the_asked_size)
/// - 後: 同じ大きさなら元のまま @test(same_size_is_unchanged)
///
/// 篩型で絞らない: 大きさはどの値でも受ける
#[must_use]
pub fn fitted(pixels: &[Pixel], from: Size<usize>, to: Size<usize>) -> Vec<Pixel> {
    if to.width == 1 || to.height == 1 || from.width > to.width.saturating_mul(2) || from.height > to.height.saturating_mul(2) {
        picked(pixels, from, to)
    } else if from.width == to.width.saturating_mul(2) && from.height == to.height.saturating_mul(2) {
        halved(pixels, from.width, to)
    } else {
        smoothed(pixels, from, to)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
