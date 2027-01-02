//! レポート表示の SysListView32 のスクロールバーの範囲 (guest/listscroll.golden)。
//!
//! Windows 実機: 縦は行の単位で、最大が項目の数 - 1、ページがクライアントに入る完全な行の数。横は画素の単位で、最大が列の幅の
//! 合計 - 1、ページがクライアントの幅。収まる向きの範囲はページが全体を含むのでバーが出ない。バーは相手の向きの場所を削るので、
//! 片方が出ると他方も要ることがある。

use sake_save::Save;
use crate::listview::state::ListView;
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

/// バーを置くきっかけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Occasion {
    /// 項目が変わった: バーが出入りすれば親が背景を消す。
    Changed,
    /// 一覧を見せた: 親は消さない (guest/listedge.golden の shown)。
    Shown,
}

/// 子の一覧の窓と中、親の中 (どれも画面の座標)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 一覧の窓。
    pub window: Rect<i32>,
    /// 一覧のクライアント。
    pub client: Rect<i32>,
    /// 親のクライアント。
    pub parent: Rect<i32>,
}

/// 親が消す所 (親のクライアントの座標の左・上・右・下): `area` のうち `hole` の外。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Erase {
    /// 消す長方形。
    pub area: [i16; 4],
    /// 残す長方形。空なら全て消す。
    pub hole: [i16; 4],
}

/// バーが出入りした一覧の親が消す所。現れたときは狭くなる新しいクライアントを残し、消えたときは窓の全体を消す (guest/listscroll.golden の inserted と emptied)。
/// `placed` のクライアントはバーを置く前のもの、`appeared` は現れたバーの様式。
///
/// # 契約
/// - 後: 一覧の窓を親の座標にした長方形と、現れたバーがあれば狭くなるクライアント @test(the_parent_erases_the_list_window)
#[must_use]
pub fn parent_erase(placed: Placed, appeared: u32) -> Erase {
    let local = |area: Rect<i32>| {
        let across = |x: i32| x.saturating_sub(placed.parent.left);
        let down = |y: i32| y.saturating_sub(placed.parent.top);
        [across(area.left), down(area.top), across(area.right), down(area.bottom)].map(i16::clamped)
    };
    let mut client = placed.client;
    if appeared & WS_VSCROLL != 0 {
        client.right = client.right.saturating_sub(SM_CXVSCROLL);
    }
    if appeared & WS_HSCROLL != 0 {
        client.bottom = client.bottom.saturating_sub(SM_CXVSCROLL);
    }
    Erase { area: local(placed.window), hole: if appeared == 0 { [0; 4] } else { local(client) } }
}

/// 出入りしたバーの様式 `styles` のバーの数。
///
/// # 契約
/// - 後: 縦と横の様式の数 @test(bar_changes_split_by_direction)
#[must_use]
pub const fn changed(styles: u32) -> u32 {
    (styles & (WS_VSCROLL | WS_HSCROLL)).count_ones()
}

/// 大きさ `full` (バーを含むクライアント) の一覧 `list` の今の中身に合う範囲。
///
/// # 契約
/// - 拒む: 項目の数が 32 ビットを超えれば `None`
/// - 後: 項目と列の幅の和と先頭の行の [`ranges`] @test(the_list_ranges_follow_its_content)
#[must_use]
pub fn list_ranges(list: &ListView, full: Size<u32>) -> Option<Bars> {
    let content = Content {
        rows: list.count()?,
        row: list.line,
        head: list.header,
        columns: list.columns.iter().fold(0_u32, |sum, column| sum.saturating_add(column.width)),
        top: list.top.absent(Absent::Unset, 0),
    };
    Some(ranges(content, full))
}

/// バーの様式の変わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changes {
    /// 現れたバーの様式。
    pub appeared: u32,
    /// 消えたバーの様式。
    pub vanished: u32,
}

/// 枠を置く前と後の様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Restyled {
    /// 前の様式。
    pub before: u32,
    /// 後の様式。
    pub after: u32,
}

/// 様式の変わり方の、バーの出入り。
///
/// # 契約
/// - 後: 片方にだけあるバーの様式 @test(bar_changes_split_by_direction)
#[must_use]
pub const fn changes(Restyled { before, after }: Restyled) -> Changes {
    const BARS: u32 = WS_VSCROLL | WS_HSCROLL;
    Changes { appeared: after & !before & BARS, vanished: before & !after & BARS }
}

/// `count` の単位のうち `page` が見え、`pos` から先が見えている範囲。ページは SetScrollInfo が置く通り、範囲の大きさ (単位が
/// 無くても 1) を超えない。
fn range(count: u32, page: u32, pos: u32) -> Range {
    Range { min: 0, max: i32::clamped(count.saturating_sub(1)), page: page.min(count.max(1)), pos: i32::clamped(pos) }
}
