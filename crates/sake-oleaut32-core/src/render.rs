//! IPicture の Render の、測った形。
//!
//! Windows 実機 (guest/olepicture.golden) で測った: 絵と同じ画素の大きさで上下を返さない二つの形 (転送先の上下を返して転送元を
//! そのまま、または転送先をそのままで転送元の上下を返す) は、どちらも絵をそのまま写す。

/// Render の測った形の、絵を写す左上の論理の座標。`pixels` は絵の画素の幅と高さ、`himetric` は HIMETRIC の幅と高さ。
///
/// # 契約
/// - 拒む: 転送先の大きさが絵の画素の大きさでない、転送元が絵の全体でない、上下を返す (二度返すか一度も返さない形を除く)、
///   左右を返す形なら `None` (Windows で測っていない)
/// - 後: 転送先の上下を返して転送元をそのまま (x, y, w, -h, 0, 0, W, H) なら (x, y - h)、転送先をそのままで転送元の上下を返す
///   (x, y, w, h, 0, H, W, -H) なら (x, y) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub fn placement(pixels: (u32, u32), himetric: (i32, i32), [x, y, cx, cy, src_x, src_y, src_cx, src_cy]: [i32; 8]) -> Option<(i32, i32)> {
    let (width, height) = (i32::try_from(pixels.0).ok()?, i32::try_from(pixels.1).ok()?);
    let (hm_width, hm_height) = himetric;
    if cx != width || src_x != 0 || src_cx != hm_width {
        return None;
    }
    if cy == height.checked_neg()? && src_y == 0 && src_cy == hm_height {
        return Some((x, y.checked_sub(height)?));
    }
    if cy == height && src_y == hm_height && src_cy == hm_height.checked_neg()? {
        return Some((x, y));
    }
    None
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
