//! 読みながら縮める割合。

use super::*;

/// JPEG を縮めて読む割合。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shrink {
    /// 元の大きさ。
    Whole,
    /// 2 分の 1。
    Half,
    /// 4 分の 1。
    Quarter,
    /// 8 分の 1。
    Eighth,
}

impl Shrink {
    /// 区画の一辺の標本の数。
    ///
    /// # 契約
    /// - 後: 8 を割合で割った数 @kani(jpegs_shrink_by_halves)
    pub(crate) const fn unit(self) -> usize {
        match self {
            Shrink::Whole => 8,
            Shrink::Half => 4,
            Shrink::Quarter => 2,
            Shrink::Eighth => 1,
        }
    }

    /// `size` の絵を縮めた大きさ。
    ///
    /// # 契約
    /// - 後: 割合で割って切り上げた幅と高さ @kani(jpegs_shrink_by_halves) @test(shrunk_jpegs_match_windows)
    #[must_use]
    pub const fn size(self, size: Size) -> Size {
        let by = match self {
            Shrink::Whole => 1,
            Shrink::Half => 2,
            Shrink::Quarter => 4,
            Shrink::Eighth => 8,
        };
        Size { width: size.width.div_ceil(by), height: size.height.div_ceil(by) }
    }

    /// この割合で読んだ `whole` の絵が、幅も高さも `wanted` 以上か。
    ///
    /// # 契約
    /// - 後: `wanted` の絵が収まれば真 @kani(jpegs_shrink_by_halves)
    #[must_use]
    pub const fn covers(self, whole: Size, wanted: Size) -> bool {
        let read = self.size(whole);
        read.width >= wanted.width && read.height >= wanted.height
    }

    /// `whole` の絵を `wanted` に縮めるとき、Windows の大きさの変換が JPEG を読む割合。
    ///
    /// # 契約
    /// - 後: 縮めた絵が幅も高さも `wanted` 以上の、一番小さい割合。無ければ元の大きさ @kani(jpegs_shrink_by_halves) @test(shrunk_jpegs_match_windows)
    #[must_use]
    pub const fn closest(whole: Size, wanted: Size) -> Shrink {
        if Shrink::Eighth.covers(whole, wanted) {
            Shrink::Eighth
        } else if Shrink::Quarter.covers(whole, wanted) {
            Shrink::Quarter
        } else if Shrink::Half.covers(whole, wanted) {
            Shrink::Half
        } else {
            Shrink::Whole
        }
    }
}
