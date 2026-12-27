//! 間接の描画の引数。
use super::*;

/// D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS。
pub(super) const MISC_INDIRECT: u32 = 0x10;

/// 間接の描画が引数を読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// 引数のバッファの MiscFlags。
    pub misc: u32,
    /// 引数の位置。
    pub offset: u32,
    /// 番号の描画か。
    pub listed: bool,
}

impl Arguments {
    /// 読むバイト数。
    ///
    /// # 契約
    /// - 拒む: 引数のバッファの旗が無いか、位置が 4 の倍数でなければ `None`
    /// - 後: 番号の描画は 5 語、他は 4 語 @test(sake::guests d3d11instance::the_default_host_matches_windows) @test(indirect_arguments_are_read_from_marked_aligned_places)
    #[must_use]
    pub const fn read_len(self) -> Option<u32> {
        if self.misc & MISC_INDIRECT == 0 || !self.offset.is_multiple_of(4) {
            None
        } else if self.listed {
            Some(20)
        } else {
            Some(16)
        }
    }
}

/// 間接の描画の引数 (DrawInstancedIndirect の 4 語か、DrawIndexedInstancedIndirect の 5 語)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indirect {
    /// インスタンス一つの頂点か番号の数。
    pub count: u32,
    /// インスタンス。
    pub instances: Instances,
    /// 初めの頂点か番号。
    pub start: u32,
    /// 番号に足す値 (番号の描画だけ。他は 0)。
    pub base: u32,
}

impl Indirect {
    /// 引数のバッファのバイトから読む。`listed` は番号の描画。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ `None`
    /// - 後: D3D11 の並びの通りの値 @test(sake::guests d3d11instance::the_default_host_matches_windows) @test(indirect_arguments_follow_the_layout)
    #[must_use]
    pub fn read(listed: bool, bytes: &[u8]) -> Option<Self> {
        let words = bytes.as_chunks::<4>().0;
        let word = |at: usize| words.get(at).copied().map(u32::from_le_bytes);
        let (base, first) = if listed { (word(3)?, word(4)?) } else { (0, word(3)?) };
        Some(Self { count: word(0)?, instances: Instances { count: word(1)?, first }, start: word(2)?, base })
    }
}
