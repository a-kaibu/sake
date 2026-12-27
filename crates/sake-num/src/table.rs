//! 同じ歩幅で並ぶ物の番地。

#[cfg(test)]
mod tests;

/// `base` から `stride` バイトずつ並ぶ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    /// 最初の番地。
    pub base: u32,
    /// 一つの歩幅。
    pub stride: u32,
}

impl Table {
    /// `index` 番の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを越えれば `None`
    /// - 後: 先頭に番号と歩幅の積を足した値 @test(entries_are_a_stride_apart)
    #[must_use]
    pub const fn at(self, index: u32) -> Option<u32> {
        match index.checked_mul(self.stride) {
            Some(offset) => self.base.checked_add(offset),
            None => None,
        }
    }
}
