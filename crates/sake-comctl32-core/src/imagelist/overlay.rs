//! 重ねる画像 (ImageList_SetOverlayImage) の覚えと、マスクから測る矩形。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imagecount.golden) で測った決まり: 重ねの番号は 1..=15 で、マスクのある並びの画像だけに
//! 置ける。覚えるのは画像の番号と、置いたときのマスクの透けない画素を囲む矩形。矩形が全て透けなければ画像の画素をそのまま写し、透ける
//! 画素があればマスクで抜いて描く。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// 重ねの番号の数 (1 から)。
pub const OVERLAYS: u32 = 15;

/// 一つの重ね。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Overlay {
    /// 画像の番号。
    pub image: u32,
    /// 矩形。
    pub bounds: Bounds,
}

/// 画像の枠の中の矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Bounds {
    /// 左上。
    pub at: Point<u32>,
    /// 幅と高さ。
    pub size: Size<u32>,
    /// 中の画素が全て透けないか。
    pub solid: bool,
}

/// 幅 `width` のマスクの画素 `mask` (行の順) の、透けない画素 (黒) を囲む矩形。透けない画素が無ければ `None`。
#[must_use]
pub fn bounds(mask: &[Option<u32>], width: u32) -> Option<Bounds> {
    let row = usize::try_from(width).ok().filter(|width| *width > 0)?;
    let opaque = |pixel: &Option<u32>| pixel.is_some_and(|pixel| pixel.trailing_zeros() >= 24);
    let mut found: Option<([u32; 2], [u32; 2])> = None;
    let mut count = 0u32;
    for (y, line) in (0u32..).zip(mask.chunks(row)) {
        for (x, _) in (0u32..).zip(line).filter(|(_, pixel)| opaque(pixel)) {
            let ([left, top], [right, bottom]) = found.absent(Absent::Unset, ([x, y], [x, y]));
            found = Some(([left.min(x), top.min(y)], [right.max(x), bottom.max(y)]));
            count = count.saturating_add(1);
        }
    }
    let ([left, top], [right, bottom]) = found?;
    let size = Size { width: right.saturating_sub(left).saturating_add(1), height: bottom.saturating_sub(top).saturating_add(1) };
    Some(Bounds { at: Point { x: left, y: top }, size, solid: size.width.saturating_mul(size.height) == count })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn the_bounds_are_the_smallest_rectangle(width in 1u32..6, bits in proptest::collection::vec(any::<bool>(), 1..30)) {
            let mask: Vec<Option<u32>> = bits.iter().map(|solid| Some(if *solid { 0 } else { 0x00FF_FFFF })).collect();
            let row = sake_num::host_len(width);
            let held: Vec<(u32, u32)> = (0u32..).zip(mask.chunks(row)).flat_map(|(y, line)| (0u32..).zip(line).filter(|(_, pixel)| **pixel == Some(0)).map(move |(x, _)| (x, y))).collect();
            let got = bounds(&mask, width);
            let (Some(left), Some(top), Some(right), Some(bottom)) = (held.iter().map(|p| p.0).min(), held.iter().map(|p| p.1).min(), held.iter().map(|p| p.0).max(), held.iter().map(|p| p.1).max()) else {
                prop_assert_eq!(got, None);
                return Ok(());
            };
            let size = Size { width: right.saturating_sub(left).saturating_add(1), height: bottom.saturating_sub(top).saturating_add(1) };
            let solid = (top..=bottom).all(|y| (left..=right).all(|x| held.contains(&(x, y))));
            prop_assert_eq!(got, Some(Bounds { at: Point { x: left, y: top }, size, solid }));
        }
    }
}
