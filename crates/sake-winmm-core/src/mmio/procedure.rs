//! 手続きと読み書きした後と入れ物を手放した後の、位置と旗の動き。

use super::{ALLOCATED, DIRTY, File};

impl File {
    /// 手続きが `count` バイト読み書きした。
    ///
    /// # 契約
    /// - 後: 手続きの位置が数だけ進む @kani(winmm_mmio_disk_moves)
    pub const fn transferred(&mut self, count: u32) {
        self.disk_at = self.disk_at.wrapping_add(count);
    }

    /// 入れ物の先頭から `got` バイトを読んだ。
    ///
    /// # 契約
    /// - 後: 読める終わりが入れ物の先頭から数だけ先 @kani(winmm_mmio_fill_spans)
    pub const fn filled(&mut self, got: u32) {
        self.end_read = self.buffer.wrapping_add(got);
    }

    /// 入れ物の先頭から読める終わりまでの数。
    ///
    /// # 契約
    /// - 後: 読める終わりと入れ物の先頭の差 @kani(winmm_mmio_fill_spans)
    #[must_use]
    pub const fn pending(&self) -> u32 {
        self.end_read.wrapping_sub(self.buffer)
    }

    /// 書き出した後: DIRTY を下ろす。
    ///
    /// # 契約
    /// - 後: 他の旗は変わらない @test(dropping_a_mark_keeps_the_rest)
    pub const fn written_back(&mut self) {
        self.flags &= !DIRTY;
    }

    /// 入れ物を返した後: ALLOCATED を下ろす。
    ///
    /// # 契約
    /// - 後: 他の旗は変わらない @test(dropping_a_mark_keeps_the_rest)
    pub const fn released(&mut self) {
        self.flags &= !ALLOCATED;
    }
}
