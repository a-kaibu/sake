//! ウィンドウの面の画素の位置の計算: 枠の層とクライアントの重ね方、画面への重ね方、描いた文字の覚えの要約。
//!
//! 画素は 32 ビット ([`PIXEL`] バイト) で、上の行から並ぶ。

use crate::shared::PIXEL;
use sake_geom::{Point, Rect, Size};
use sake_num::host_len;
use sake_raster::gdi::region::Area;
use std::ops::Range;

/// 大きさ `size` の面の画素の数。あふれは飽和。
#[must_use]
pub fn pixels(size: Size<u32>) -> usize {
    host_len(size.width).saturating_mul(host_len(size.height))
}

/// 大きい面の中に置いた長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inset {
    /// 大きい面の幅。
    pub width: u32,
    /// 大きい面の左上から長方形の左上まで。
    pub offset: Point<i64>,
    /// 長方形の大きさ。
    pub size: Size<u32>,
}

impl Inset {
    /// ウィンドウの長方形 `window` の面に、クライアントの長方形 `client` を置いた形 (どちらも画面の座標)。
    #[must_use]
    pub fn client(window: Rect<i32>, client: Rect<i32>) -> Inset {
        let offset = Point {
            x: i64::from(client.left).saturating_sub(i64::from(window.left)),
            y: i64::from(client.top).saturating_sub(i64::from(window.top)),
        };
        let (Size { width, height: _ }, Size { width: inner_width, height: inner_height }) = (window.size(), client.size());
        Inset { width, offset, size: Size { width: inner_width, height: inner_height } }
    }

    /// 大きい面の `at` 番目の画素が長方形の中なら、長方形の中の番号。
    #[must_use]
    pub fn index(&self, at: usize) -> Option<usize> {
        let width = host_len(self.width).max(1);
        let x = i64::try_from(at.checked_rem(width)?).ok()?.checked_sub(self.offset.x)?;
        let y = i64::try_from(at.checked_div(width)?).ok()?.checked_sub(self.offset.y)?;
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        (x < self.size.width && y < self.size.height).then(|| host_len(y).saturating_mul(host_len(self.size.width)).saturating_add(host_len(x)))
    }
}

/// 左上が `origin` のウィンドウから見た、大きさ `screen` の画面 (ウィンドウの座標)。
#[must_use]
pub fn screen_from(origin: Point<i32>, screen: Size<i32>) -> Area {
    let at = Point { x: 0i64.saturating_sub(i64::from(origin.x)), y: 0i64.saturating_sub(i64::from(origin.y)) };
    Area::at(at, Size { width: i64::from(screen.width), height: i64::from(screen.height) })
}

/// クライアントの長方形 `client` (画面の座標) の画素 `canvas` を、大きさ `size` の画面の画素 `screen` の上に重ねる。画面の外の
/// 所と、どちらかの並びが足りない行は書かない。
pub fn overlay_client(screen: &mut [u8], size: Size<u32>, client: Rect<i32>, canvas: &[u8]) {
    let whole = Rect { left: 0, top: 0, right: size.width.cast_signed(), bottom: size.height.cast_signed() };
    let Some(seen) = whole.overlap(client) else { return };
    // 幅 `across` の面の (x, y) の画素のバイトの位置。
    let byte = |across: i32, y: i32, x: i32| host_len(y.unsigned_abs().saturating_mul(across.unsigned_abs()).saturating_add(x.unsigned_abs())).saturating_mul(PIXEL);
    let length = byte(0, 0, seen.right.saturating_sub(seen.left));
    let across = client.right.saturating_sub(client.left);
    for y in seen.top..seen.bottom {
        let from = byte(across, y.saturating_sub(client.top), seen.left.saturating_sub(client.left));
        let to = byte(whole.right, y, seen.left);
        if let (Some(to), Some(line)) = (screen.get_mut(to..to.saturating_add(length)), canvas.get(from..from.saturating_add(length))) {
            to.copy_from_slice(line);
        }
    }
}

/// 幅 `width` 画素の面の中の長方形 `area` の、行ごとのバイトの範囲 (上の行から)。長方形が面の左右をはみ出るか、負の座標か
/// 逆向きなら `None`。
#[must_use]
pub fn row_ranges(width: u32, area: Rect<i32>) -> Option<Vec<Range<usize>>> {
    let width = host_len(width);
    let (left, right) = (usize::try_from(area.left).ok()?, usize::try_from(area.right).ok()?);
    if right > width || left > right {
        return None;
    }
    (usize::try_from(area.top).ok()?..usize::try_from(area.bottom).ok()?)
        .map(|row| {
            let start = row.checked_mul(width)?.checked_add(left)?.checked_mul(PIXEL)?;
            Some(start..start.checked_add(right.checked_sub(left)?.checked_mul(PIXEL)?)?)
        })
        .collect()
}

/// FNV-1a の始めの値。
pub const DIGEST_START: u64 = 0xCBF2_9CE4_8422_2325;
/// FNV-1a の掛ける素数。
const PRIME: u64 = 0x0000_0100_0000_01B3;

/// 要約 `start` に `bytes` を続けた要約 (FNV-1a)。
#[must_use]
pub fn digest(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start, |sum, &byte| (sum ^ u64::from(byte)).wrapping_mul(PRIME))
}

#[cfg(test)]
mod tests;
