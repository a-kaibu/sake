//! 画像の矩形の切り出し。

use sake_geom::Size;

#[cfg(test)]
mod tests;

/// 幅 `width` の画像の中の矩形 `from` (左・上・右・下)。
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// 矩形。
    pub from: [u32; 4],
    /// 画像の幅 (画素)。
    pub width: u32,
}

impl Part {
    /// 矩形の大きさ。
    ///
    /// # 契約
    /// - 後: 幅は右引く左、高さは下引く上。右が左より小さければ 0 (上下も同じ) @test(a_cut_keeps_the_pixels_of_the_rectangle)
    ///
    /// 篩型で絞らない: どの値でも (下回れば 0)
    #[must_use]
    pub const fn size(self) -> Size<u32> {
        let [left, top, right, bottom] = self.from;
        Size { width: right.saturating_sub(left), height: bottom.saturating_sub(top) }
    }

    /// 行の間を詰めた画像の画素 `pixels` (一画素は `step` 要素) から矩形を切り出し、行の間を詰めて返す。
    ///
    /// # 契約
    /// - 拒む: 矩形が画素の外へ出れば `None`
    /// - 後: 矩形の行を上から並べたもの @test(a_cut_keeps_the_pixels_of_the_rectangle)
    ///
    /// 篩型で絞らない: どの値でも (外へ出れば拒む)
    #[must_use]
    pub fn cut<T: Copy>(self, pixels: &[T], step: usize) -> Option<Vec<T>> {
        let [left, top, _, _] = self.from;
        let Size { width, height } = self.size();
        let stride = usize::try_from(self.width).ok()?.checked_mul(step)?;
        let skip = usize::try_from(left).ok()?.checked_mul(step)?;
        let line = usize::try_from(width).ok()?.checked_mul(step)?;
        let mut made = Vec::new();
        for row in 0..height {
            let y = usize::try_from(top.checked_add(row)?).ok()?;
            let start = y.checked_mul(stride)?.checked_add(skip)?;
            made.extend_from_slice(pixels.get(start..start.checked_add(line)?)?);
        }
        Some(made)
    }
}
