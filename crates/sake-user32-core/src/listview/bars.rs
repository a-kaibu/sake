//! レポート表示の SysListView32 のスクロールバーの範囲 (guest/listscroll.golden)。
//!
//! Windows 実機: 縦は行の単位で、最大が項目の数 - 1、ページがクライアントに入る完全な行の数。横は画素の単位で、最大が列の幅の
//! 合計 - 1、ページがクライアントの幅。収まる向きの範囲はページが全体を含むのでバーが出ない。バーは相手の向きの場所を削るので、
//! 片方が出ると他方も要ることがある。

use sake_geom::{Rect, Size};
use sake_num::{Absent, Clamped, OrAbsent};

use crate::bar::SM_CXVSCROLL;
use crate::scroll::Range;
use crate::styles::{WS_HSCROLL, WS_VSCROLL};

#[cfg(test)]
mod tests;

/// 範囲を決める一覧の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    /// 項目の数。
    pub rows: u32,
    /// 行の高さ (画素)。
    pub row: u32,
    /// 行の上の見出しの高さ (画素)。
    pub head: u32,
    /// 列の幅の合計 (画素)。
    pub columns: u32,
    /// 縦の位置 (先頭の行)。
    pub top: u32,
}

/// 縦と横の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bars {
    /// 縦のバー。
    pub vertical: Range,
    /// 横のバー。
    pub horizontal: Range,
}

/// バーの無いときのクライアントの大きさ `full` の一覧の中身 `content` の範囲。
///
/// # 契約
/// - 後: 上のモジュールの決まり。バーが出る向きは、ページが範囲より小さい向き @test(the_ranges_of_the_measured_list) @test(a_bar_shows_exactly_when_its_content_overflows) @test(sake::guests listscroll::the_default_host_matches_windows)
#[must_use]
pub fn ranges(content: Content, full: Size<u32>) -> Bars {
    let bar = SM_CXVSCROLL.unsigned_abs();
    let fit = |height: u32| height.saturating_sub(content.head).checked_div(content.row).absent(Absent::DividedByZero, 0);
    let narrow = full.width.saturating_sub(bar);
    let mut vertical = content.rows > fit(full.height);
    let horizontal = content.columns > if vertical { narrow } else { full.width };
    if horizontal && !vertical {
        vertical = content.rows > fit(full.height.saturating_sub(bar));
    }
    let height = if horizontal { full.height.saturating_sub(bar) } else { full.height };
    let width = if vertical { narrow } else { full.width };
    Bars { vertical: range(content.rows, fit(height), content.top), horizontal: range(content.columns, width, 0) }
}

/// スクロールバー `appeared` (現れた WS_VSCROLL か WS_HSCROLL) がクライアント `client` から削る帯。親はそこだけを消去する
/// (guest/listscroll.golden)。どちらも現れなければ `None`。
///
/// # 契約
/// - 後: 縦なら右の端の SM_CXVSCROLL の幅、横なら下の端の高さ @test(a_strip_is_the_room_the_bar_takes)
#[must_use]
pub fn strip(client: Rect<i32>, appeared: u32) -> Option<Rect<i32>> {
    if appeared & WS_VSCROLL != 0 {
        Some(Rect { left: client.right.saturating_sub(SM_CXVSCROLL), ..client })
    } else if appeared & WS_HSCROLL != 0 {
        Some(Rect { top: client.bottom.saturating_sub(SM_CXVSCROLL), ..client })
    } else {
        None
    }
}

/// `count` の単位のうち `page` が見え、`pos` から先が見えている範囲。ページは SetScrollInfo が置く通り、範囲の大きさ (単位が
/// 無くても 1) を超えない。
fn range(count: u32, page: u32, pos: u32) -> Range {
    Range { min: 0, max: i32::clamped(count.saturating_sub(1)), page: page.min(count.max(1)), pos: i32::clamped(pos) }
}
