//! 見える一覧の項目の行の、枡ごとの描き方 (Windows 実機 guest/listshow.golden)。
//!
//! - 画面に入る行を上から順に、列の順に描く。行は一部だけ見えるものも描く。
//! - 文字は行の高さの真ん中。初めの列の文字は像の右端 (像が無ければ左端) から 4 画素、他の列は左寄せなら列の左端から 6、右寄せなら
//!   右端から 6 画素の内側。
//! - 像は初めの列の左端から 2 画素、行の高さの真ん中。
//! - 内側の幅に入らない文字は省いて ([`super::cut`])、寄せ方に依らず左端から描く。終わりの列の他は、列の外に出る分を描かない
//!   (guest/listellipsis.golden)。
//! - 初めの列の内側の幅は、右の余白が 2 画素。
//! - フォーカスの無い一覧は、LVS_SHOWSELALWAYS なら選んだ項目の文字の後ろ (LVIR_SELECTBOUNDS の像の右) を COLOR_3DFACE で塗り、
//!   他は選びを描かない。
//! - フォーカスのある一覧の選んだ項目は、同じ矩形を COLOR_HIGHLIGHT で塗り、文字を COLOR_HIGHLIGHTTEXT で描く。像は
//!   ILD_SELECTED で描く。フォーカスの項目は同じ矩形を点線で囲む (選んでいない項目は塗らない)。

use sake_gdi32_core::look::Smoothing;
use sake_geom::{Point, Size};
use sake_save::Save;
use sake_raster::gdi::region::Area;
use sake_num::{Absent, Clamped, OrAbsent};

use super::label::Label;
use super::rows::ASKED_IMAGE;
use super::state::ListView;
use super::{FOCUSED, SELECTED};
use crate::cases::User32Case;
use crate::look::{Draw, Ink};
use crate::color::Color;

#[cfg(test)]
mod tests;

/// 初めの列の文字の、列の左端からの画素。
const FIRST: i64 = 4;
/// 像の、列の左端からの画素。
const IMAGE: i64 = 2;
/// 他の列の文字の、列の端からの画素。
const MARGIN: i64 = 6;
/// 初めの列の文字の、列の右端からの画素。
const FIRST_END: i64 = 2;
/// LVCFMT_CENTER。
const CENTER: u32 = 2;
/// LVCFMT_LEFT と LVCFMT_RIGHT。
const LEFT: u32 = 0;
const RIGHT: u32 = 1;

/// 描く枡。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cell {
    /// 項目。
    pub item: u32,
    /// 列 (副項目)。
    pub column: u32,
}

/// 一覧を描くときの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Painting {
    /// クライアントの高さ。
    pub height: u32,
    /// 一覧にフォーカスがあるか。
    pub focused: bool,
    /// LVS_SHOWSELALWAYS。
    pub keeps_selection: bool,
}

/// 一覧が描く枡を、描く順に。
///
/// # 契約
/// - 拒む: 親に像の番号を問う項目、行全体を選ぶ一覧の描く選びと点線、他の状態の項目、並べ替えた列の順、罫線は描き方を測っていないので `VisibleControlRepaint` @test(only_plain_rows_are_painted)
/// - 後: 先頭の行から、上の端がクライアントに入る行の全ての列 @test(the_cells_of_the_visible_rows) @test(sake::guests listshow::the_default_host_matches_windows)
pub fn cells(list: &ListView, painting: Painting) -> Result<Vec<Cell>, User32Case> {
    let Painting { height, focused, keeps_selection } = painting;
    let plain = list.rows.iter().all(|row| row.image != ASKED_IMAGE) && list.order.leads_with_the_first() && !list.extended.gridlines() && list.rows.iter().all(|row| {
        let shown = (focused || keeps_selection) && row.state & SELECTED != 0 || focused && row.state & FOCUSED != 0;
        row.state & !(SELECTED | FOCUSED) == 0 && !(shown && list.extended.full_row())
    });
    if !plain {
        return Err(User32Case::VisibleControlRepaint);
    }
    let view = list.view(height);
    let (Some(count), Ok(columns)) = (list.count(), u32::try_from(list.columns.len())) else {
        return Err(User32Case::VisibleControlRepaint);
    };
    let mut cells = Vec::new();
    let mut item = view.top;
    while item < count && view.row_top(item) < height {
        cells.extend((0..columns).map(|column| Cell { item, column }));
        item = item.saturating_add(1);
    }
    Ok(cells)
}

/// 枡の場所と寄せ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 列の左端。
    pub left: i64,
    /// 列の幅。
    pub width: u32,
    /// 行の上の端。
    pub top: i64,
    /// 初めの列か。
    pub first: bool,
    /// LVCFMT_*。
    pub format: u32,
    /// 並びの終わりの列か。
    pub last: bool,
    /// 行の高さ。
    pub row: u32,
    /// 初めの列の像の大きさ (像の無い一覧と他の列は 0)。
    pub icon: Size<u32>,
    /// 初めの列の選びの描き方。
    pub mark: Mark,
    /// 初めの列を点線で囲むか。
    pub caret: bool,
}

/// 選びの描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// 描かない。
    Plain,
    /// フォーカスの無い一覧に残す選び。
    Kept,
    /// フォーカスのある一覧の選び。
    Lit,
}

impl ListView {
    /// 枡 `cell` の場所。無い列は `None`。
    ///
    /// # 契約
    /// - 後: 列の左端は前の列の幅の和、上の端は行の上の端 @test(the_cells_of_the_visible_rows)
    #[must_use]
    pub fn place(&self, cell: Cell, Painting { height, focused, keeps_selection }: Painting) -> Option<Place> {
        let at = usize::try_from(cell.column).ok()?;
        let column = self.columns.get(at)?;
        let left = self.columns.iter().take(at).fold(0_i64, |sum, column| sum.saturating_add(i64::from(column.width)));
        let top = i64::from(self.view(height).row_top(cell.item));
        let first = cell.column == 0;
        let icon = match self.images.icon {
            Some(icon) if first => Size { width: icon.width, height: icon.height },
            _ => Size { width: 0, height: 0 },
        };
        let selected = first && self.row(cell.item).is_some_and(|row| row.state & SELECTED != 0);
        let caret = first && focused && self.row(cell.item).is_some_and(|row| row.state & FOCUSED != 0);
        let mark = match (selected, focused, keeps_selection) {
            (true, true, _) => Mark::Lit,
            (true, false, true) => Mark::Kept,
            _ => Mark::Plain,
        };
        let last = at.saturating_add(1) == self.columns.len();
        Some(Place { left, width: column.width, top, first, format: column.format, last, row: self.line, icon, mark, caret })
    }
}

/// 高さ `height` のものを、行の高さの真ん中に置く上の端。
fn centred(place: Place, height: u32) -> i64 {
    place.top.saturating_add(i64::from(place.row.saturating_sub(height) / 2))
}

/// 枡 `place` の像の左上。像の無い枡は `None`。
///
/// # 契約
/// - 後: 列の左端から 2 画素、行の高さの真ん中 @test(an_image_sits_at_the_left_of_the_first_column) @test(sake::guests listshow::the_default_host_matches_windows)
#[must_use]
pub fn image_at(place: Place) -> Option<Point<i64>> {
    (place.icon.width != 0).then(|| Point { x: place.left.saturating_add(IMAGE), y: centred(place, place.icon.height) })
}

/// 枡の内側の、文字の左端の列の左端からの画素。
fn start(place: Place) -> i64 {
    if place.first { FIRST.saturating_add(i64::from(place.icon.width)) } else { MARGIN }
}

/// 枡 `place` の内側の、文字に使える幅。
///
/// # 契約
/// - 後: 列の幅から文字の左端と右の余白 (初めの列は 2 画素、他の列は 6 画素) を引いた幅 @test(a_text_stays_inside_its_column)
#[must_use]
pub fn room(place: Place) -> i64 {
    let end = if place.first { FIRST_END } else { MARGIN };
    i64::from(place.width).saturating_sub(start(place)).saturating_sub(end)
}

/// 枡に描く文字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 描くバイト (省いた後のもの)。
    pub bytes: Vec<u8>,
    /// `bytes` の大きさ。
    pub extent: Size<u32>,
    /// 省く前の文字の幅。
    pub whole: u32,
}

/// 文字 `shown` を枡 `place` に描くもの。選びは文字の後ろに塗る。
///
/// # 契約
/// - 拒む: 左寄せ・右寄せ・中央の他の書式と、左寄せでない初めの列は `VisibleControlRepaint` @test(a_text_stays_inside_its_column)
/// - 後: 選んだ枡の面とフォーカスの点線、行の真ん中の、寄せた位置の文字 (空の文字は描かない)。省いた文字は左端から @test(a_text_stays_inside_its_column) @test(a_chosen_cell_is_filled_behind_the_text) @test(sake::guests listellipsis::the_default_host_matches_windows)
pub fn cell_ops<B>(place: Place, Shown { bytes: text, extent, whole }: Shown) -> Result<Vec<Draw<B>>, User32Case> {
    let Place { left, width, top, first, format, last, icon, row, mark, caret } = place;
    let mut draws = Vec::new();
    if mark != Mark::Plain || caret {
        let label = Label { text: i32::clamped(whole), column: width, icon: icon.width };
        let (from, to) = (i64::from(label.start()), i64::from(label.right()));
        let area = Area { left: left.saturating_add(from), top, right: left.saturating_add(to), bottom: top.saturating_add(i64::from(row)) };
        match mark {
            Mark::Plain => {}
            Mark::Kept => draws.push(Draw::Fill(area, Ink::System(Color::Face3d))),
            Mark::Lit => draws.push(Draw::Fill(area, Ink::System(Color::Highlight))),
        }
        if caret {
            // 点線は下の色との排他的論理和なので、白で描く (COLOR_WINDOW の上は黒、COLOR_HIGHLIGHT の上は橙になる)。
            draws.push(Draw::Dots(area, Ink::System(Color::HighlightText)));
        }
    }
    if text.is_empty() {
        return Ok(draws);
    }
    if !matches!(format, LEFT | RIGHT | CENTER) || first && format != LEFT {
        return Err(User32Case::VisibleControlRepaint);
    }
    let (room, wide) = (room(place), i64::from(extent.width));
    let cut = i64::from(whole) > room;
    let x = match format {
        _ if cut => left.saturating_add(start(place)),
        RIGHT => left.saturating_add(i64::from(width)).saturating_sub(MARGIN).saturating_sub(wide),
        CENTER => left.saturating_add(start(place)).saturating_add(room.saturating_sub(wide) / 2),
        _ => left.saturating_add(start(place)),
    };
    if cut && !last {
        draws.push(Draw::Within(Area { left, top, right: left.saturating_add(i64::from(width)), bottom: top.saturating_add(i64::from(row)) }));
    }
    let ink = if mark == Mark::Lit { Color::HighlightText } else { Color::WindowText };
    draws.push(Draw::Text(Point { x, y: centred(place, extent.height) }, text, Ink::System(ink), Smoothing::Font));
    Ok(draws)
}

impl super::scroll::View {
    /// 項目 `item` の行の上の端。
    ///
    /// # 契約
    /// - 後: 先頭の行は初めの行の上の端で、後の行は行の高さの分ずつ下 @test(the_cells_of_the_visible_rows)
    #[must_use]
    pub fn row_top(self, item: u32) -> u32 {
        item.checked_sub(self.top).absent(Absent::NotFound, 0).saturating_mul(self.row).saturating_add(self.head)
    }
}
