//! インデックスのバイトの並び。

/// インデックス一つの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 16 ビット。
    Short,
    /// 32 ビット。
    Long,
}

impl Width {
    /// インデックス一つのバイト数。
    ///
    /// # 契約
    /// - 後: 2 か 4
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
