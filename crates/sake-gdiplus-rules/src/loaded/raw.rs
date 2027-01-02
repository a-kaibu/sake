//! 読んだファイルの形式。

/// 絵の元の形式 (`GdipGetImageRawFormat`)。読んだファイルの形式か、メモリの絵。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sake_save::Save)]
pub enum RawFormat {
    /// 読んだのでない絵と、回した絵。
    #[default]
    Memory,
    /// BMP のファイル。
    Bmp,
    /// JPEG のファイル。
    Jpeg,
    /// PNG のファイル。
    Png,
    /// GIF のファイル。
    Gif,
    /// ICO のファイル。
    Icon,
}

impl RawFormat {
    /// 形式を表す GUID の並び。
    ///
    /// # 契約
    /// - 後: `{b96b3caX-0728-11d3-9d7b-0000f81ef32e}` の 16 バイト。X は形式ごとに違う @proptest(sake_gdiplus_rules::loaded::tests::each_raw_format_has_its_own_guid)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        let low = match self {
            RawFormat::Memory => 0xaa,
            RawFormat::Bmp => 0xab,
            RawFormat::Jpeg => 0xae,
            RawFormat::Png => 0xaf,
            RawFormat::Gif => 0xb0,
            RawFormat::Icon => 0xb5,
        };
        [low, 0x3c, 0x6b, 0xb9, 0x28, 0x07, 0xd3, 0x11, 0x9d, 0x7b, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e]
    }
}
