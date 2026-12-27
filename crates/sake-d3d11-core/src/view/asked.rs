//! 作った見え方に尋ねること: 返す説明、旗、重なり。
use super::*;

impl<R: PartialEq> View<R> {
    /// GetDesc の書く語 (次元の使う語だけ)。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元なら `None`
    /// - 後: 形・次元の番号・(深さなら旗)・段・枚の語 @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub fn described(&self) -> Option<Vec<u32>> {
        let Range { mips: (mip, mips), slices: (slice, slices) } = self.range;
        let mut words = vec![self.format, self.role.number(self.dimension)?];
        if self.role == Role::Depth {
            words.push(self.flags);
        }
        let shader = self.role == Role::Shader;
        match self.dimension {
            Dimension::Sampled => {}
            Dimension::SampledArray => words.extend([slice, slices]),
            Dimension::Elements if self.role != Role::Unordered => words.extend([slice, slices]),
            Dimension::Elements | Dimension::Extended => words.extend([slice, slices, self.flags]),
            Dimension::Lines | Dimension::Planes if shader => words.extend([mip, mips, slice, slices]),
            Dimension::Cubes => words.extend([mip, mips, slice, slices / 6]),
            Dimension::Line | Dimension::Plane | Dimension::Volume | Dimension::Cube if shader => words.extend([mip, mips]),
            Dimension::Line | Dimension::Plane | Dimension::Cube => words.push(mip),
            Dimension::Lines | Dimension::Planes | Dimension::Volume => words.extend([mip, slice, slices]),
        }
        Some(words)
    }

    /// D3D10 の面の GetDesc の書く語: 深さの説明には旗が無い。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元なら `None`
    /// - 後: [`View::described`] の語から、深さなら旗を除く @test(sake::guests d3d10view::the_default_host_matches_windows) @test(tests::the_direct3d_10_depth_description_has_no_flags)
    #[must_use]
    pub fn described_ten(&self) -> Option<Vec<u32>> {
        let mut words = self.described()?;
        if self.role == Role::Depth && words.len() > 2 {
            words.remove(2);
        }
        Some(words)
    }

    /// 見る資源が構造の並びでない (`structured` でない) 見え方が、D3D10 の面に答えるか。
    ///
    /// # 契約
    /// - 後: 順番の無い見え方、BUFFEREX の次元、旗のある深さ、構造の並びは答えない @test(sake::guests d3d10view::the_default_host_matches_windows) @test(tests::only_direct3d_10_views_answer_direct3d_10)
    #[must_use]
    pub const fn legacy(&self, structured: bool) -> bool {
        !structured && !matches!(self.role, Role::Unordered) && !matches!(self.dimension, Dimension::Extended) && !self.read_only()
    }

    /// 版1の GetDesc1 の書く語 (版0の語の後に、2D のシェーダと描く先の見え方は面の番号 0)。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元なら `None`
    /// - 後: [`View::described`] の語と、一枚か枚の並びなら面の番号 @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(tests::the_later_description_adds_the_plane)
    #[must_use]
    pub fn described_later(&self) -> Option<Vec<u32>> {
        let mut words = self.described()?;
        if matches!(self.dimension, Dimension::Plane | Dimension::Planes) {
            words.push(0);
        }
        Some(words)
    }

    /// 深さの見え方・順番の無いバッファの見え方・旗を持つバッファの見え方の旗。
    ///
    /// # 契約
    /// - 後: 作った時の旗 @test(sake::guests d3d11compute::the_default_host_matches_windows)
    #[must_use]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// 追記か数えの旗の付いた順番の無い見え方か。
    ///
    /// # 契約
    /// - 後: 順番の無い見え方で、旗のどちらかがあるときだけ真 @test(sake::guests d3d11append::the_default_host_matches_windows)
    #[must_use]
    pub fn counted(&self) -> bool {
        self.role == Role::Unordered && self.flags & COUNTED != 0
    }

    /// 語の並びとして見えるバッファ (構造の並びか、生の見え方) か。
    ///
    /// # 契約
    /// - 後: 要素の見え方で、形が 0 か生の旗があるときだけ真 @test(sake::guests d3d11clears::the_default_host_matches_windows)
    #[must_use]
    pub fn words(&self) -> bool {
        self.dimension == Dimension::Elements && (self.format == 0 || self.flags & RAW_VIEW != 0)
    }

    /// 深さかステンシルを書かない見え方 (D3D11_DSV_READ_ONLY_DEPTH・READ_ONLY_STENCIL) か。
    ///
    /// # 契約
    /// - 後: 深さの見え方で、旗のどれかがあれば真 @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub const fn read_only(&self) -> bool {
        matches!(self.role, Role::Depth) && self.flags != 0
    }

    /// 同じ資源の重なる番を見るか。
    ///
    /// # 契約
    /// - 後: 資源が同じで、段と枚の範囲がどちらも重なるなら真 (3D のテクスチャのシェーダの見え方は奥行きの全て、バッファは範囲が離れていても重なる) @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        let meet = |(a, m): (u32, u32), (b, n): (u32, u32)| a < b.saturating_add(n) && b < a.saturating_add(m);
        let whole = matches!(self.dimension.shape(), Shape::Buffer | Shape::Volume);
        self.resource == other.resource && meet(self.range.mips, other.range.mips) && (whole || meet(self.range.slices, other.range.slices))
    }
}
