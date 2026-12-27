//! 一番近い色を引く表。

use super::*;

/// 色の上の 4 ビットずつから、最も近いパレットの番目への表 (赤・緑・青の順に 16 段ずつ)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub(crate) struct Nearest(pub(super) Vec<u8>);

impl Nearest {
    /// パレットの先頭の、`depth` で書ける番目までの色の表を作る。
    ///
    /// # 契約
    /// - 後: 段の色 (4 ビットの 17 倍、不透明) との差の二乗の和 (透明度も含む) が最も小さい、最初の番目 @test(nearest_colors_match_a_plain_search)
    pub(crate) fn new(palette: &Palette, depth: Depth) -> Nearest {
        let mut best = vec![(u32::MAX, 0_u8); 4096];
        for (index, color) in (0..=depth.mask()).zip(&palette.colors) {
            let [blue, green, red, alpha] = color.to_le_bytes();
            let clear = square(alpha, 255);
            for (plane, step) in best.as_chunks_mut::<256>().0.iter_mut().zip(0_u8..) {
                let far = clear.wrapping_add(square(red, step.wrapping_mul(17)));
                for (line, step) in plane.as_chunks_mut::<16>().0.iter_mut().zip(0_u8..) {
                    let far = far.wrapping_add(square(green, step.wrapping_mul(17)));
                    for (cell, step) in line.iter_mut().zip(0_u8..) {
                        let far = far.wrapping_add(square(blue, step.wrapping_mul(17)));
                        if far < cell.0 {
                            *cell = (far, index);
                        }
                    }
                }
            }
        }
        let mut table = Vec::with_capacity(4096);
        for (_, index) in best {
            table.push(index);
        }
        Nearest(table)
    }

    /// 画素に最も近い色の番目。画素の透明度は見ない。
    ///
    /// # 契約
    /// - 後: 画素の段の番目 @test(nearest_colors_match_a_plain_search)
    pub(crate) fn index(&self, [blue, green, red, _]: Pixel) -> u8 {
        let cell = usize::from(red >> 4) << 8 | usize::from(green & 0xf0) | usize::from(blue >> 4);
        self.0.get(cell).copied().absent(Absent::PastEnd, 0)
    }
}

/// 二つの明るさの差の二乗。
///
/// # 契約
/// - 後: 0 から 65025 @kani(distances_are_squares)
pub(crate) const fn square(a: u8, b: u8) -> u32 {
    let apart = u32::from_le_bytes([a.abs_diff(b), 0, 0, 0]);
    apart.wrapping_mul(apart)
}
