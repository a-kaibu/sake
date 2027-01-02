//! 小さい段を読まない平らなテクスチャの標本。画素の足跡と面の選び方が要らないので、取り方ごとの繰り返しから直接読む。

use super::*;

/// 一番大きい段だけを読むテクスチャの、標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::fixed3d) enum Single {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの重みの和。
    Linear,
}

impl Texture<'_> {
    /// 足跡に依らず一番大きい段の一つの面を読むテクスチャの、標本の取り方。
    ///
    /// # 契約
    /// - 拒む: 立方体か体積か、小さい段を読むか、異方性なら `None`
    /// - 後: 点か線形 @test(a_single_level_samples_as_the_full_path_does)
    pub(in crate::fixed3d) const fn single(&self) -> Option<Single> {
        if !matches!(self.body, Body::Flat) || self.mips.is_some() {
            return None;
        }
        match self.filter {
            Filter::Point => Some(Single::Point),
            Filter::Linear => Some(Single::Linear),
            Filter::Anisotropic(_) => None,
        }
    }

    /// [`Self::single`] が点のテクスチャの、座標 `at` の標本。
    ///
    /// # 契約
    /// - 後: [`Self::sample`] と同じ値 @test(a_single_level_samples_as_the_full_path_does)
    pub(in crate::fixed3d) fn point_sample(&self, at: [f64; 2], sums: Sums) -> Rgba {
        self.nearest(&self.level, at).mixed(None, 0, sums)
    }

    /// [`Self::single`] が線形のテクスチャの、座標 `at` の標本。
    ///
    /// # 契約
    /// - 後: [`Self::sample`] と同じ値 @test(a_single_level_samples_as_the_full_path_does)
    pub(in crate::fixed3d) fn linear_sample(&self, at: [f64; 2], sums: Sums) -> Rgba {
        self.weighted(&self.level, at).mixed(None, 0, sums)
    }
}

#[cfg(test)]
mod tests;
