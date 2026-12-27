//! CPU が Lock できる深度の面 (D3DFMT_D16_LOCKABLE) の画素と、描くときの置き場の間の写し。
//!
//! 画素は 16 ビットの深度 (下の位の byte が先) で、描くときの置き場は画素ごとに深度 (上の 24 ビット) とステンシル (下の 8 ビット) である
//! (`sake_raster::fixed3d` の `Depths`)。16 ビットの面にステンシルは無い。

#[cfg(test)]
mod tests;

/// 16 ビットの深度の面の行の並び。
#[derive(Clone, Copy, Debug)]
pub struct Lines {
    /// 一行の byte 数。
    pub pitch: usize,
    /// 左から数える画素の数。
    pub width: usize,
}

/// 一行が `pitch` byte で、左から `width` 画素の深度が並ぶ `pixels` を、描くときの置き場にする。
///
/// # 契約
/// - 後: 行の順に、画素ごとの深度を 8 ビット上へ寄せた値。行の残りの byte は読まない @test(sake_d3d9_core::d3d8::depth) @test(sake::guests d3d8depth::the_default_host_matches_windows)
#[must_use]
pub fn widened(pixels: &[u8], Lines { pitch, width }: Lines) -> Vec<u32> {
    let mut depths = Vec::new();
    for row in pixels.chunks_exact(pitch.max(1)) {
        for pixel in row.as_chunks::<2>().0.iter().take(width) {
            depths.push(u32::from(u16::from_le_bytes(*pixel)) << 8);
        }
    }
    depths
}

/// 描くときの置き場 `depths` を、一行が `pitch` byte で左から `width` 画素の `pixels` へ書く。
///
/// # 契約
/// - 後: 画素ごとに置き場の値の 8 ビット目から上の 16 ビット。行の残りの byte は変えない @test(sake_d3d9_core::d3d8::depth) @test(sake::guests d3d8depth::the_default_host_matches_windows)
pub fn narrow(depths: &[u32], pixels: &mut [u8], Lines { pitch, width }: Lines) {
    for (row, line) in pixels.chunks_exact_mut(pitch.max(1)).zip(depths.chunks(width.max(1))) {
        for (pixel, depth) in row.as_chunks_mut::<2>().0.iter_mut().zip(line.iter().take(width)) {
            let [_, low, high, _] = depth.to_le_bytes();
            *pixel = [low, high];
        }
    }
}
