//! 線形の標本の読む四つのテクセルを、8 ビット 4 段の形式ではまとめて読む。番号を写すのは横と縦の二つずつで済む。

use super::*;

impl Texture<'_> {
    /// 段 `level` の列 `columns` と行 `rows` の交わる四つのテクセルの赤・緑・青・アルファ。左上・右上・左下・右下の順。
    ///
    /// # 契約
    /// - 拒む: 画素が 4 バイトの 8 ビットの色の形式でないか、縁の色を読む番号か、画素のバイトが足りなければ `None`
    /// - 後: [`Self::whole`] の四つの値 @test(the_four_texels_read_together_are_the_ones_read_alone)
    pub(super) fn quad(&self, level: &Level<'_>, [columns, rows]: [[i32; 2]; 2]) -> Option<[Rgba<u8>; 4]> {
        if !self.format.is_color_word() {
            return None;
        }
        let [across, down] = self.address;
        let (width, height) = (i32::from(level.width), i32::from(level.height));
        let column = |at: i32| Some(host_len(across.index(at, width)?.unsigned_abs()).wrapping_mul(4));
        let row = |at: i32| Some(host_len(down.index(at, height)?.unsigned_abs()).wrapping_mul(level.pitch));
        let ([left, right], [top, bottom]) = (columns, rows);
        let (left, right, top, bottom) = (column(left)?, column(right)?, row(top)?, row(bottom)?);
        let texel = |start: usize| {
            let raw = level.texels.get(start..)?.first_chunk::<4>()?;
            Some(self.format.whole(raw, self.palette))
        };
        Some([texel(top.wrapping_add(left))?, texel(top.wrapping_add(right))?, texel(bottom.wrapping_add(left))?, texel(bottom.wrapping_add(right))?])
    }
}

#[cfg(test)]
mod tests;
