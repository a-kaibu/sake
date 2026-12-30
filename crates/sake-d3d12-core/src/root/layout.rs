//! 根の署名の置き方と標本器。

use sake_save::Save;

/// 静的なサンプラー (D3D12_STATIC_SAMPLER_DESC1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sampler {
    /// Filter。
    pub filter: u32,
    /// AddressU・AddressV・AddressW。
    pub address: [u32; 3],
    /// MipLODBias (単精度のビット)。
    pub bias: u32,
    /// MaxAnisotropy。
    pub anisotropy: u32,
    /// ComparisonFunc。
    pub comparison: u32,
    /// BorderColor。
    pub border: u32,
    /// MinLOD (単精度のビット)。
    pub min_lod: u32,
    /// MaxLOD (単精度のビット)。
    pub max_lod: u32,
    /// ShaderRegister。
    pub reg: u32,
    /// RegisterSpace。
    pub space: u32,
    /// ShaderVisibility。
    pub visibility: u32,
    /// Flags (1.0 と 1.1 では 0)。
    pub flags: u32,
}

/// ゲストのヒープの一つのブロックに、版の順で並べた記述の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Layout {
    /// それぞれの記述の、ブロックの初めからの位置。
    pub offsets: [u32; 3],
    /// ブロックの大きさ。
    pub len: u32,
}

/// 要素 `each` バイトが `count` 個の並び。
#[derive(Clone, Copy)]
pub struct Elements {
    /// 要素の数。
    pub count: u32,
    /// 一つの大きさ。
    pub each: u32,
}

impl Sampler {
    /// 旗の前の 13 語。
    ///
    /// # 契約
    /// - 後: d3d12.h の宣言の順の欄 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_sampler_words_round_trip)
    #[must_use]
    pub const fn words(&self) -> [u32; 13] {
        let [u, v, w] = self.address;
        [self.filter, u, v, w, self.bias, self.anisotropy, self.comparison, self.border, self.min_lod, self.max_lod, self.reg, self.space, self.visibility]
    }
}

impl Layout {
    /// ブロックを `block` に取ったときの、三つの記述の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットを超えるなら None
    /// - 後: `block` と位置の和 @test(three_descriptions_are_laid_end_to_end)
    #[must_use]
    pub fn placed(self, block: u32) -> Option<[u32; 3]> {
        let mut at = [0u32; 3];
        for (place, offset) in at.iter_mut().zip(self.offsets) {
            *place = block.checked_add(offset)?;
        }
        Some(at)
    }
}

impl Elements {
    /// 並び全体のバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ None
    /// - 後: 数と大きさの積 @test(an_array_is_as_long_as_its_elements)
    #[must_use]
    pub const fn bytes(self) -> Option<u32> {
        self.count.checked_mul(self.each)
    }
}
