//! レポート表示の SysListView32 の、縦の見えている行。
//!
//! Windows 実機 (guest/listpage.golden) で測った決まり (既定のフォントの隠れた一覧):
//! - 行の高さは一覧のフォントの tmHeight に 1 を足した画素で (guest/listfont.golden、既定は Segoe UI 9 ポイントの 16)、1 ページは
//!   クライアントの高さに入る完全な行の数 (0 のこともある)。
//! - 項目を見えるようにするときは、先頭の行より上ならその項目を先頭にし、ページの下へ出るならその項目がページの最後になるだけ
//!   下げる。0 行のページでは項目の次の行が先頭になる。一部だけ見える行は見えていないとみなす。
//! - 大きさを変えても、項目を足しても消しても、先頭の行は変わらない。全て消すと 0 に戻る。

use sake_num::{Absent, Clamped, OrAbsent};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 行の高さ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowHeight(pub u32);

impl RowHeight {
    /// フォントを設定していない一覧の行 (Segoe UI 9 ポイント)。
    pub const DEFAULT: RowHeight = RowHeight(16);

    /// tmHeight が `text_height` のフォントの行の高さ。
    ///
    /// # 契約
    /// - 後: 文字の高さに 1 を足す @test(a_row_is_one_pixel_taller_than_the_text) @test(sake::guests listfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_text(text_height: i32) -> RowHeight {
        RowHeight(text_height.unsigned_abs().saturating_add(1))
    }
}

/// クライアントの高さ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Height(pub u32);

/// 行の上の見出しの高さ (画素、見出しを置いていない一覧は 0)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header(pub u32);

/// 列の幅 (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Width(pub u32);

/// 縦の見えている行。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct View {
    /// 先頭の行。
    #[save(1)]
    pub top: u32,
    /// 完全に見える行の数。
    #[save(2)]
    pub page: u32,
    /// 行の高さ (画素)。
    #[save(3, absent = 16)]
    pub row: u32,
    /// 行の上の見出しの高さ (画素)。
    #[save(4, absent = 0)]
    pub head: u32,
}

impl View {
    /// クライアントの高さ `height` の一覧の、先頭の行 `top` からの見え方。
    ///
    /// # 契約
    /// - 後: ページは見出しを除いた高さに入る完全な行の数 @test(a_page_is_the_whole_rows_of_the_height) @test(sake::guests listimages::the_default_host_matches_windows)
    #[must_use]
    pub fn of(top: u32, height: Height, row: RowHeight, head: Header) -> View {
        View { top, page: height.0.saturating_sub(head.0).checked_div(row.0).absent(Absent::DividedByZero, 0), row: row.0, head: head.0 }
    }

    /// `item` が見えるようにした先頭の行。
    ///
    /// # 契約
    /// - 後: 見えている項目なら変えない。そうでなければ、動く量が一番少ない先頭の行 @test(showing_an_item_moves_the_least)
    #[must_use]
    pub const fn shown(self, item: u32) -> u32 {
        if item < self.top {
            item
        } else if item >= self.top.saturating_add(self.page) {
            item.saturating_add(1).saturating_sub(self.page)
        } else {
            self.top
        }
    }

    /// 項目 `item` の行の矩形 (LVIR_BOUNDS、左上と右下)。幅は `widths` の列の幅の合計。
    ///
    /// # 契約
    /// - 後: 先頭の行が見出しのすぐ下で行の高さずつ下がり、上へ出た行は負 @test(a_row_is_placed_from_the_top_row) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub fn bounds(self, item: u32, widths: &[Width]) -> [u32; 4] {
        let mut width = 0u32;
        for column in widths {
            width = width.wrapping_add(column.0);
        }
        let top = item.wrapping_sub(self.top).wrapping_mul(self.row).wrapping_add(self.head);
        [0, top, width, top.wrapping_add(self.row)]
    }

    /// 縦の位置 `y` (クライアント座標の画素) にある項目。`count` は項目の数。
    ///
    /// # 契約
    /// - 後: 先頭の行から下へ数えた項目で、行の外 (見出しの上と項目の後ろ) は `None` @test(a_point_finds_the_row_drawn_there) @test(sake::guests listfont::the_default_host_matches_windows)
    #[must_use]
    pub fn item_at(self, y: i32, count: u32) -> Option<u32> {
        let y = u32::try_from(y).ok().and_then(|y| y.checked_sub(self.head))?;
        let below = y.checked_div(self.row)?;
        self.top.checked_add(below).filter(|&item| item < count)
    }

    /// ページ送りで動く行の数。
    const fn stride(self) -> u32 {
        if self.page > 1 { self.page.saturating_sub(1) } else { 1 }
    }

    /// フォーカス `focus` からの PageUp の移る先。
    ///
    /// # 契約
    /// - 後: フォーカスが先頭の行より下なら先頭の行、そうでなければ 1 ページ弱だけ上 (0 で止まる) @test(paging_goes_to_the_edge_of_the_page_first) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub const fn page_up(self, focus: Option<u32>) -> u32 {
        match focus {
            Some(at) if at > self.top => self.top,
            Some(at) => at.saturating_sub(self.stride()),
            None => 0,
        }
    }

    /// フォーカス `focus` からの PageDown の移る先 (項目の数では止めていない)。
    ///
    /// # 契約
    /// - 後: フォーカスが一番下の完全に見える行より上ならその行、そうでなければ 1 ページ弱だけ下 @test(paging_goes_to_the_edge_of_the_page_first) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub fn page_down(self, focus: Option<u32>) -> u32 {
        // フォーカスの無い一覧は、先頭の一つ前にあるとみなす。
        let from = match focus {
            Some(at) => i64::from(at),
            None => -1,
        };
        let last = i64::from(self.top).saturating_add(i64::from(self.page)).saturating_sub(1);
        let to = if from < last { last } else { from.saturating_add(i64::from(self.stride())) };
        u32::clamped(to)
    }
}
