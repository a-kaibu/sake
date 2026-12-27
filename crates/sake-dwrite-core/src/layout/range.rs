//! DWRITE_TEXT_RANGE を値で受ける引数。

use sake_winapi::portable::{Class, Lost, Portable};
use sake_winapi::word::Word;

/// 値で渡る DWRITE_TEXT_RANGE (初めと長さ)。32 ビットの呼び出しでは二語、x64 では一つのレジスタの下と上の 32 ビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    first: u32,
    length: u32,
}

impl TextRange {
    /// 初めと長さ。
    #[must_use]
    pub const fn words(self) -> [u32; 2] {
        [self.first, self.length]
    }
}

impl Portable for TextRange {
    const CLASS: Class = Class::Full;
    const WORDS: usize = 2;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        let [a, b, c, d, e, f, g, h] = slot.to_le_bytes();
        Ok(Self { first: u32::from_le_bytes([a, b, c, d]), length: u32::from_le_bytes([e, f, g, h]) })
    }
}
