//! 共有メモリの見え方の範囲。Windows 実機との照合は guest/wicsection.c。

use super::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 見え方を置ける位置の刻み。
pub const GRANULARITY: u32 = 0x1_0000;

/// 共有メモリの中の、行の並ぶ画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pixels {
    /// 行の幅 (バイト)。
    pub stride: u32,
    /// 行の数。
    pub height: u32,
    /// 一行目の、共有メモリの中の位置。
    pub offset: u32,
}

/// 画素を含む見え方の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// 見え方の始まりの位置 ([`GRANULARITY`] の倍数)。
    pub low: u32,
    /// 見え方の中の画素の位置。
    pub inner: u32,
    /// 見え方の大きさ。
    pub len: u32,
}

impl Pixels {
    /// 画素の全ての行を含む見え方。
    ///
    /// # 契約
    /// - 拒む: 行を全て並べた大きさか、見え方の大きさが 32 ビットに収まらなければ `ValueOverflow` @kani(wic_section_windows_hold_the_rows)
    /// - 後: 始まりは [`GRANULARITY`] の倍数で、始まりと中の位置の和は `offset`、大きさは中の位置と行の和 @kani(wic_section_windows_hold_the_rows) @test(a_view_holds_every_row) @test(sake::guests wicsection::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (拒む)
    pub fn view(self) -> Result<View, Refusal> {
        let inner = self.offset & GRANULARITY.wrapping_sub(1);
        let len = self.stride.checked_mul(self.height).and_then(|rows| rows.checked_add(inner)).ok_or(Refusal::ValueOverflow)?;
        Ok(View { low: self.offset ^ inner, inner, len })
    }
}
