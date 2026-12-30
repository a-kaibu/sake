//! レポート表示の SysListView32 の、項目の文字の矩形と点の当たり。
//!
//! Windows 実機 (guest/listfont.golden) で測った決まり (画像の無い一覧):
//! - 項目の文字は左端 2 画素から。LVIR_LABEL の右端は最初の列の幅、LVIR_SELECTBOUNDS と点の当たりの右端は、文字の幅に 8 を足した
//!   所 (空の文字はフォントに依らず 47 を足した所) で、最初の列の幅を越えない。
//! - 画像の無い一覧の LVIR_ICON は左端も右端も 2。
//! - 小さい像のある一覧は像が 2 画素から像の幅だけ置かれ、文字はその後ろから (guest/listimages.golden)。行全体を選ぶ一覧は、
//!   列の中の像と文字の外の点も項目に当たる。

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

/// 文字の幅 (GetTextExtentPoint32A の幅) と、最初の列の幅と、像の幅 (像が無ければ 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    /// 文字の幅。
    pub text: i32,
    /// 最初の列の幅。
    pub column: u32,
    /// 像の幅。
    pub icon: u32,
}

/// 幅 `icon` の像 (無ければ 0) の後ろの、文字の左端。
///
/// # 契約
/// - 後: 2 に像の幅を足す @test(the_text_starts_after_the_image)
#[must_use]
pub const fn text_start(icon: u32) -> u32 {
    LEFT.saturating_add(icon)
}

/// 一字ずつ測った幅の和。
///
/// # 契約
/// - 拒む: 和が 32 ビットの符号付きの数に収まらなければ `None`
/// - 後: 幅の和 @test(letter_widths_add_up)
#[must_use]
pub fn text_width(letters: &[i32]) -> Option<i32> {
    letters.iter().try_fold(0_i32, |total, &letter| total.checked_add(letter))
}

/// 項目の行の上の点が当たる部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 像。
    Icon,
    /// 文字。
    Label,
}

impl Label {
    /// LVIR_LABEL の左端 (像の右端)。
    ///
    /// # 契約
    /// - 後: 2 に像の幅を足す @test(a_selection_ends_after_the_text_within_the_column) @test(sake::guests listimages::the_default_host_matches_windows)
    #[must_use]
    pub const fn start(self) -> u32 {
        text_start(self.icon)
    }

    /// LVIR_SELECTBOUNDS の右端。
    ///
    /// # 契約
    /// - 後: 文字の左端に文字の幅と 8 (空なら 47) を足し、列の幅で止める @test(a_selection_ends_after_the_text_within_the_column) @test(sake::guests listfont::the_default_host_matches_windows)
    #[must_use]
    pub fn right(self) -> u32 {
        let text = u32::clamped(self.text);
        let padded = if text == 0 { EMPTY } else { text.saturating_add(MARGIN) };
        self.start().saturating_add(padded).min(self.column)
    }

    /// 横の位置 `x` (クライアント座標の画素) が当たる部分。
    ///
    /// # 契約
    /// - 後: 2 から像の右端の手前は像、そこから右端の手前は文字、他は無し @test(a_selection_ends_after_the_text_within_the_column) @test(sake::guests listimages::the_default_host_matches_windows)
    #[must_use]
    pub fn part(self, x: i32) -> Option<Part> {
        let x = u32::try_from(x).ok().filter(|&x| x >= LEFT && x < self.right())?;
        Some(if x < self.start() { Part::Icon } else { Part::Label })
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
