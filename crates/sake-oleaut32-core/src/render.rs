//! IPicture の Render の、測った形。
//!
//! Windows 実機 (guest/olepicture.golden) で測った: 絵と同じ画素の大きさで上下を返さない二つの形 (転送先の上下を返して転送元を
//! そのまま、または転送先をそのままで転送元の上下を返す) は、どちらも絵をそのまま写す。

use sake_geom::Size;

/// Render の矩形の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 転送先の左端。
    pub x: i32,
    /// 転送先の上端。
    pub y: i32,
    /// 転送先の幅。
    pub cx: i32,
    /// 転送先の高さ。
    pub cy: i32,
    /// 転送元の左端。
    pub src_x: i32,
    /// 転送元の上端。
    pub src_y: i32,
    /// 転送元の幅。
    pub src_cx: i32,
    /// 転送元の高さ。
    pub src_cy: i32,
}

/// Render の測った形の、絵を写す左上の論理の座標。`pixels` は絵の画素の大きさ、`himetric` は HIMETRIC の大きさ。
///
/// # 契約
/// - 拒む: 転送先の大きさが絵の画素の大きさでない、転送元が絵の全体でない、上下を返す (二度返すか一度も返さない形を除く)、
///   左右を返す形なら `None` (Windows で測っていない)
/// - 後: 転送先の上下を返して転送元をそのまま (x, y, w, -h, 0, 0, W, H) なら (x, y - h)、転送先をそのままで転送元の上下を返す
///   (x, y, w, h, 0, H, W, -H) なら (x, y) @test(sake::guests olepicture::the_default_host_matches_windows)
#[must_use]
pub fn placement(pixels: Size<u32>, himetric: Size<i32>, asked: Asked) -> Option<(i32, i32)> {
    let Asked { x, y, cx, cy, src_x, src_y, src_cx, src_cy } = asked;
    let (width, height) = (i32::try_from(pixels.width).ok()?, i32::try_from(pixels.height).ok()?);
    if cx != width || src_x != 0 || src_cx != himetric.width {
        return None;
    }
    if cy == height.checked_neg()? && src_y == 0 && src_cy == himetric.height {
        return Some((x, y.checked_sub(height)?));
    }
    if cy == height && src_y == himetric.height && src_cy == himetric.height.checked_neg()? {
        return Some((x, y));
    }
    None
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
