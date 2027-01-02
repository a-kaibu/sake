//! ぼかしの画素の計算 (gdiplus.dll の `CConvolve`)。
//!
//! 半径が 20 以上なら 2 の冪で縮めてから畳み込み、直線で広げる。畳み込みは横の次に縦で、重みは 8 ビットの固定小数の表。
//! 半径が 20 未満のとき、Windows の縦の畳み込みは初めの数行にしか書かない (呼び出し元が行数を渡す)。

use super::Blur;

mod kernel;
mod line;

use kernel::Kernel;

/// ぼかす長方形。
#[derive(Debug)]
pub struct Area {
    /// 不透明度を掛けない色 (ARGB) の、上の行から順の並び。
    pub pixels: Vec<u32>,
    /// 1 行の画素の数。
    pub width: usize,
    /// 半径が 20 未満のとき、縦の畳み込みを書く行の数 (上から)。
    pub rows_down: usize,
}

/// `area` を `params` でぼかす。
///
/// # 契約
/// - 後: 各色ごとに横、次に縦の順で畳み込む。半径 20 未満の縦は上の `rows_down` 行だけ @test(sake_gdiplus_rules::effect::blur::tests::one_white_pixel_spreads_sideways) @test(sake_gdiplus_rules::effect::blur::tests::a_blur_keeps_the_size)
pub fn blur(area: &mut Area, params: Blur) {
    let kernel = Kernel::of(f32::from_bits(params.radius));
    let edge = params.expand != 0;
    let width = area.width;
    if width == 0 || area.pixels.is_empty() {
        return;
    }
    for shift in [0, 8, 16, 24] {
        let mut plane: Vec<u8> = area.pixels.iter().map(|&pixel| byte_at(pixel, shift)).collect();
        for row in plane.chunks_exact_mut(width) {
            line::blur(row, &kernel, edge);
        }
        let height = area.pixels.len().div_ceil(width);
        let rows = if kernel.shrinks() { height } else { area.rows_down.min(height) };
        down(&mut plane, (width, rows), &kernel, edge);
        for (pixel, value) in area.pixels.iter_mut().zip(plane) {
            *pixel = (*pixel & !(0xFF << shift)) | (u32::from(value) << shift);
        }
    }
}

/// `pixel` のビット `shift` からの 1 バイト。
const fn byte_at(pixel: u32, shift: u32) -> u8 {
    let [byte, ..] = (pixel >> shift).to_le_bytes();
    byte
}

/// 列ごとに畳み込み、上の `rows` 行だけに書く。
fn down(plane: &mut [u8], (width, rows): (usize, usize), kernel: &Kernel, edge: bool) {
    for x in 0..width {
        let mut column: Vec<u8> = plane.iter().skip(x).step_by(width).copied().collect();
        line::blur(&mut column, kernel, edge);
        for (slot, value) in plane.iter_mut().skip(x).step_by(width).take(rows).zip(column) {
            *slot = value;
        }
    }
}

#[cfg(test)]
mod tests;
