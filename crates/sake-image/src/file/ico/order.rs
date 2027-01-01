//! Windows が ICO の絵を返す順。
//!
//! 二枚の比べ方は幅・高さ・深さの式で、実機の全ての組と合う。三枚以上は、順が一つに決まると測った形だけを並べる。

use crate::Size;
use crate::file::Unread;

/// 全て同じと比べる絵の並びを測った枚数の上限。
const TIED: usize = 17;

/// 絵の中身の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// 深さ (ビット) の DIB。
    Dib(u32),
    /// PNG。深さは 32 と比べる。
    Png,
}

/// 並べる絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// 大きさ。
    pub(super) size: Size,
    /// 中身の形。
    pub(super) source: Source,
}

/// DIB の絵の辺と深さ。
#[derive(Clone, Copy)]
struct Dib {
    /// 幅。
    width: i64,
    /// 高さ。
    height: i64,
    /// 深さ。
    bits: i64,
}

/// DIB の絵 `dib` を PNG の絵 `png` と比べる四つの式。
///
/// # 契約
/// - 後: どれかが負なら DIB が先、全て正なら PNG が先 @test(pairs_are_ordered_as_windows)
fn against_png(dib: Dib, png: Size) -> [i64; 4] {
    let (width, height) = (i64::from(png.width), i64::from(png.height));
    let sum = width.saturating_add(height);
    let deeper = dib.bits.saturating_sub(32);
    let wide = dib.width.saturating_add(deeper.saturating_mul(2));
    let narrow = dib.width.saturating_sub(deeper);
    [
        wide.saturating_add(dib.height.saturating_mul(2)).saturating_sub(sum),
        sum.saturating_mul(2).saturating_sub(narrow.saturating_mul(2)).saturating_sub(dib.height),
        width.saturating_sub(narrow).saturating_add(dib.height).saturating_mul(2).saturating_sub(height),
        wide.saturating_sub(dib.height).saturating_sub(width).saturating_add(height.saturating_mul(2)),
    ]
}

/// 二枚だけのとき、`first` が `second` より先か。どちらも先でなければ、目録の後の絵が先になる。
///
/// # 契約
/// - 後: 上の通り。二枚を入れ替えても両方は先にならない @test(pairs_are_ordered_as_windows) @test(no_pair_goes_both_ways)
fn before(first: Shape, second: Shape) -> bool {
    let dib = |size: Size, bits: u32| Dib { width: i64::from(size.width), height: i64::from(size.height), bits: i64::from(bits) };
    match (first.source, second.source) {
        (Source::Png, Source::Png) => u64::from(first.size.width).saturating_add(u64::from(first.size.height)) < u64::from(second.size.width).saturating_add(u64::from(second.size.height)),
        (Source::Dib(bits), Source::Png) => against_png(dib(first.size, bits), second.size).iter().any(|&value| value < 0),
        (Source::Png, Source::Dib(bits)) => against_png(dib(second.size, bits), first.size).iter().all(|&value| value > 0),
        (Source::Dib(own), Source::Dib(other)) => {
            let (a, b) = (dib(first.size, own), dib(second.size, other));
            let width = a.width.saturating_add(a.bits.saturating_sub(b.bits).saturating_mul(2));
            let twice = width.saturating_mul(2);
            let votes = [
                twice.saturating_add(a.height) > b.width.saturating_mul(2).saturating_add(b.height.saturating_mul(4)),
                width.saturating_sub(a.height) > b.width.saturating_sub(b.height),
                twice.saturating_add(a.height.saturating_mul(4)) > b.width.saturating_mul(2).saturating_add(b.height),
            ];
            votes.into_iter().filter(|&vote| vote).count() >= 2
        }
    }
}

/// 三枚以上の正方形の同じ深さの DIB の、大きさの鍵。一番大きい辺の半分からは同じ大きさになる。
///
/// # 契約
/// - 拒む: 正方形でないか、PNG か、深さが違えば `Unmeasured` @test(unmeasured_sets_are_not_ordered)
/// - 後: 小さい絵は辺、ほかは一番大きい辺 @test(sets_are_ordered_as_windows)
fn keys(shapes: &[Shape]) -> Result<Vec<u32>, Unread> {
    let Some(&first) = shapes.first() else { return Err(Unread::Unmeasured) };
    let alike = |shape: &Shape| matches!(shape.source, Source::Dib(_)) && shape.source == first.source && shape.size.width == shape.size.height;
    if !shapes.iter().all(alike) {
        return Err(Unread::Unmeasured);
    }
    let largest = shapes.iter().fold(0, |largest: u32, shape| largest.max(shape.size.width));
    Ok(shapes.iter().map(|shape| if shape.size.width.saturating_mul(2) < largest { shape.size.width } else { largest }).collect())
}

/// 間隔を半分ずつ縮める挿入の並べ替え。鍵の同じ二つも入れ替える。
///
/// # 契約
/// - 後: 鍵の大きい順の、番目の並び @test(sets_are_ordered_as_windows) @test(every_set_keeps_every_frame)
fn sorted(keys: &[u32]) -> Vec<usize> {
    let mut places: Vec<usize> = (0..keys.len()).collect();
    let mut gap = keys.len() / 2;
    while gap > 0 {
        for end in gap..keys.len() {
            let mut at = end;
            while let Some(low) = at.checked_sub(gap) {
                let swaps = match (places.get(low).and_then(|&place| keys.get(place)), places.get(at).and_then(|&place| keys.get(place))) {
                    (Some(low), Some(high)) => low <= high,
                    (Some(_) | None, None) | (None, Some(_)) => false,
                };
                if !swaps {
                    break;
                }
                places.swap(low, at);
                at = low;
            }
        }
        gap /= 2;
    }
    places
}

/// 目録の順の絵を Windows が返す順の、元の番目の並び。
///
/// # 契約
/// - 拒む: 三枚以上で、順が決まると測っていない組は `Unmeasured` @test(unmeasured_sets_are_not_ordered)
/// - 後: 全ての番目を一度ずつ持つ並び @test(every_set_keeps_every_frame) @test(sets_are_ordered_as_windows)
pub(super) fn order(shapes: &[Shape]) -> Result<Vec<usize>, Unread> {
    match *shapes {
        [] => Ok(Vec::new()),
        [_] => Ok(vec![0]),
        [first, second] => Ok(if before(first, second) { vec![0, 1] } else { vec![1, 0] }),
        _ => {
            let keys = keys(shapes)?;
            let largest = keys.iter().fold(0, |largest: u32, &key| largest.max(key));
            let big = keys.iter().filter(|&&key| key == largest).count();
            let mut smaller: Vec<u32> = keys.iter().copied().filter(|&key| key != largest).collect();
            smaller.sort_unstable();
            smaller.dedup();
            let unique = big == 1 && smaller.len().saturating_add(1) == keys.len();
            let tied = big == keys.len() && keys.len() <= TIED;
            if keys.len() == 3 || unique || tied { Ok(sorted(&keys)) } else { Err(Unread::Unmeasured) }
        }
    }
}

#[cfg(test)]
mod tests;
