//! インデックスのバイトの並び。

/// インデックス一つの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// D3DFMT_INDEX16。
    Short,
    /// D3DFMT_INDEX32。
    Long,
}

impl Width {
    /// D3DFORMAT の語 `format` の幅。
    ///
    /// # 契約
    /// - 拒む: インデックスの形式でなければ `None`
    /// - 後: INDEX16 (101) か INDEX32 (102) の幅 @test(sake::guests d3d9copy::the_default_host_matches_windows) @kani(d3d9_index_widths)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[must_use]
    pub const fn from_format(format: u32) -> Option<Self> {
        match format {
            101 => Some(Width::Short),
            102 => Some(Width::Long),
            _ => None,
        }
    }

    /// インデックス一つのバイト数。
    ///
    /// # 契約
    /// - 後: 2 か 4 @kani(d3d9_index_widths)
    #[flux_rs::spec(fn(Self) -> u32{v: v == 2 || v == 4})]
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Width::Short => 2,
            Width::Long => 4,
        }
    }

    /// 小さい端で並ぶ、この幅のインデックス `bytes` の番号。
    ///
    /// # 契約
    /// - 後: 並びの順の番号。一つに足りない終わりのバイトは読まない @test(sake::guests d3d9copy::the_default_host_matches_windows) @test(sake::guests d3d8draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (分けるだけ)
    #[must_use]
    pub fn numbers(self, bytes: &[u8]) -> Vec<u32> {
        match self {
            Width::Short => bytes.as_chunks::<2>().0.iter().map(|index| u32::from(u16::from_le_bytes(*index))).collect(),
            Width::Long => bytes.as_chunks::<4>().0.iter().map(|index| u32::from_le_bytes(*index)).collect(),
        }
    }
}
