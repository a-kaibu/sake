//! レポート表示の SysListView32 の、項目の文字の矩形と点の当たり。
//!
//! Windows 実機 (guest/listfont.golden) で測った決まり (画像の無い一覧):
//! - 項目の文字は左端 2 画素から。LVIR_LABEL の右端は最初の列の幅、LVIR_SELECTBOUNDS と点の当たりの右端は、文字の幅に 8 を足した
//!   所 (空の文字はフォントに依らず 47 を足した所) で、最初の列の幅を越えない。
//! - 画像の無い一覧の LVIR_ICON は左端も右端も 2。

use sake_num::Clamped;

use super::scroll::Width;

#[cfg(test)]
mod tests;

/// 項目の文字の左端 (画素)。
pub const LEFT: u32 = 2;

/// 文字の幅に足す余白 (画素)。
const MARGIN: u32 = 8;

/// 空の文字の幅の代わりに足す画素。
const EMPTY: u32 = 47;

/// 文字の幅 (GetTextExtentPoint32A の幅) と、最初の列の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    /// 文字の幅。
    pub text: i32,
    /// 最初の列の幅。
    pub column: u32,
}

impl Label {
    /// LVIR_SELECTBOUNDS の右端。
    ///
    /// # 契約
    /// - 後: 2 に文字の幅と 8 (空なら 47) を足し、列の幅で止める @test(a_selection_ends_after_the_text_within_the_column) @test(sake::guests listfont::the_default_host_matches_windows)
    #[must_use]
    pub fn right(self) -> u32 {
        let text = u32::clamped(self.text);
        let padded = if text == 0 { EMPTY } else { text.saturating_add(MARGIN) };
        LEFT.saturating_add(padded).min(self.column)
    }

    /// 横の位置 `x` (クライアント座標の画素) が項目の文字に当たるか。
    ///
    /// # 契約
    /// - 後: 2 から右端の手前まで @test(a_selection_ends_after_the_text_within_the_column) @test(sake::guests listfont::the_default_host_matches_windows)
    #[must_use]
    pub fn hit(self, x: i32) -> bool {
        u32::try_from(x).is_ok_and(|x| x >= LEFT && x < self.right())
    }
}

/// 文字の無い所の横の位置 `x` の副項目: 初めの列の中は 0、全ての列の右は -1。他の列は測っていないので `None`。
///
/// # 契約
/// - 拒む: 二つ目より後の列の中と負の位置は `None`
/// - 後: 初めの列は 0、列の合計より右は -1 @test(a_miss_names_the_first_column_or_none) @test(sake::guests listclick::the_default_host_matches_windows)
#[must_use]
pub fn missed(x: i32, widths: &[Width]) -> Option<i32> {
    let Ok(x) = u32::try_from(x) else {
        return None;
    };
    let mut total = 0u32;
    for width in widths {
        total = total.saturating_add(width.0);
    }
    if x >= total {
        return Some(-1);
    }
    widths.first().filter(|first| x < first.0).map(|_| 0)
}
