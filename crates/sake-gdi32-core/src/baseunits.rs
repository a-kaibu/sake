//! ダイアログの基準の単位と、Edit の左の余白。

use sake_raster::division::floor_div;

#[cfg(test)]
mod tests;

/// 送り幅 `advances` の和。
///
/// # 契約
/// - 後: 64 ビットの和 @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub fn total(advances: &[i32]) -> i64 {
    advances.iter().fold(0i64, |sum, &advance| sum.saturating_add(i64::from(advance)))
}

/// 52 字の幅の和 `width` から、基準の単位の幅 (平均の幅) を丸めて出す。
///
/// # 契約
/// - 後: (`width` / 26 + 1) / 2 の切り捨て @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub fn base_across(width: i64) -> i64 {
    floor_div(floor_div(width, 26).saturating_add(1), 2)
}

/// 文字の枠の左へはみ出す画素の数 `over` と、基準の単位の幅 `across`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overhang {
    /// はみ出す画素の数。
    pub over: i32,
    /// 基準の単位の幅。
    pub across: i32,
}

impl Overhang {
    /// Edit の左の余白: 基準の単位の幅の半分。
    ///
    /// # 契約
    /// - 拒む: はみ出しが半分より小さければ (測っていない) `None`
    /// - 後: 半分 @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[must_use]
    pub const fn margin(self) -> Option<i32> {
        let half = self.across.wrapping_div(2);
        if self.over < half { None } else { Some(half) }
    }
}
