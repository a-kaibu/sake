//! BMP のファイルの見出しと画素の置き場所の突き合わせ (guest/olebmp.golden)。

use std::ops::Range;

/// BITMAPFILEHEADER の大きさ。
pub const FILE_HEADER: usize = 14;

/// BMP のファイルの、画素の置き場所を言う値。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelsAt {
    /// 塊の中の、見出しから画素までのバイト数。
    pub bits_at: u32,
    /// 画素のバイトの数。
    pub bits_len: u32,
    /// ファイルの見出しの大きさの欄。
    pub size_field: u32,
    /// ファイルの見出しの画素の位置の欄。
    pub offset_field: u32,
}

impl PixelsAt {
    /// ファイルの中の画素の範囲。
    ///
    /// # 契約
    /// - 拒む: 画素の位置の欄が見出しのすぐ後でない、大きさの欄が画素の終わりに届かなければ `None`
    /// - 後: 見出しの後の `bits_len` バイト @test(the_range_follows_the_header)
    #[must_use]
    pub fn range(self) -> Option<Range<usize>> {
        let start = usize::try_from(self.bits_at).ok()?.checked_add(FILE_HEADER)?;
        let end = start.checked_add(usize::try_from(self.bits_len).ok()?)?;
        (usize::try_from(self.offset_field) == Ok(start) && usize::try_from(self.size_field).ok()? >= end).then_some(start..end)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::PixelsAt;

    proptest! {
        #[test]
        fn the_range_follows_the_header(bits_at in 0..1000_u32, bits_len in 0..1000_u32, extra in 0..10_u32) {
            let at = bits_at.saturating_add(14);
            let end = at.saturating_add(bits_len);
            let good = PixelsAt { bits_at, bits_len, size_field: end.saturating_add(extra), offset_field: at };
            let found = good.range().map(|range| (range.start, range.len()));
            prop_assert_eq!(found, usize::try_from(at).ok().zip(usize::try_from(bits_len).ok()));
            prop_assert_eq!(PixelsAt { offset_field: at.saturating_add(1), ..good }.range(), None);
            if bits_len > 0 {
                prop_assert_eq!(PixelsAt { size_field: end.saturating_sub(1), ..good }.range(), None);
            }
        }
    }
}
