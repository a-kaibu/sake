//! 見える一覧の項目の行の、枡ごとの描き方 (Windows 実機 guest/listshow.golden)。
//!
//! - 画面に入る行を上から順に、列の順に描く。行は一部だけ見えるものも描く。
//! - 文字は行の高さの真ん中。初めの列の文字は像の右端 (像が無ければ左端) から 4 画素、他の列は左寄せなら列の左端から 6、右寄せなら
//!   右端から 6 画素の内側。
//! - 像は初めの列の左端から 2 画素、行の高さの真ん中。

use sake_gdi32_core::look::Smoothing;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};

use super::rows::ASKED_IMAGE;
use super::state::ListView;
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
/// LVCFMT_LEFT と LVCFMT_RIGHT。
const LEFT: u32 = 0;
const RIGHT: u32 = 1;

/// 描く枡。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 項目。
    pub item: u32,
    /// 列 (副項目)。
    pub column: u32,
}

/// クライアントの高さ `height` の一覧が描く枡を、描く順に。
///
/// # 契約
/// - 拒む: 親に像の番号を問う項目、選びかフォーカスのある項目、並べ替えた列の順、罫線は描き方を測っていないので `VisibleControlRepaint` @test(only_plain_rows_are_painted)
/// - 後: 先頭の行から、上の端がクライアントに入る行の全ての列 @test(the_cells_of_the_visible_rows) @test(sake::guests listshow::the_default_host_matches_windows)
pub fn cells(list: &ListView, height: u32) -> Result<Vec<Cell>, User32Case> {
    let plain = list.rows.iter().all(|row| row.image != ASKED_IMAGE) && list.order.leads_with_the_first() && !list.extended.gridlines() && list.rows.iter().all(|row| row.state == 0);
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
    /// 行の高さ。
    pub row: u32,
    /// 初めの列の像の大きさ (像の無い一覧と他の列は 0)。
    pub icon: Size<u32>,
}

impl ListView {
    /// 枡 `cell` の場所。無い列は `None`。
    ///
    /// # 契約
    /// - 後: 列の左端は前の列の幅の和、上の端は行の上の端 @test(the_cells_of_the_visible_rows)
    #[must_use]
    pub fn place(&self, cell: Cell, height: u32) -> Option<Place> {
        let at = usize::try_from(cell.column).ok()?;
        let column = self.columns.get(at)?;
        let left = self.columns.iter().take(at).fold(0_i64, |sum, column| sum.saturating_add(i64::from(column.width)));
        let top = i64::from(self.view(height).row_top(cell.item));
        let first = cell.column == 0;
        let icon = match self.images.icon {
            Some(icon) if first => Size { width: icon.width, height: icon.height },
            _ => Size { width: 0, height: 0 },
        };
        Some(Place { left, width: column.width, top, first, format: column.format, row: self.line, icon })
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

/// 大きさ `extent` の ANSI の文字 `text` を枡 `place` に描くもの。空の文字は何も描かない。
///
/// # 契約
/// - 拒む: 左寄せと右寄せの他の書式と、列の内側に入らない文字は省き方を測っていないので `VisibleControlRepaint` @test(a_text_stays_inside_its_column)
/// - 後: 行の真ん中の、寄せた位置の COLOR_WINDOWTEXT の文字 @test(a_text_stays_inside_its_column) @test(sake::guests listshow::the_default_host_matches_windows)
pub fn cell_ops<B>(place: Place, text: Vec<u8>, extent: Size<u32>) -> Result<Vec<Draw<B>>, User32Case> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let Place { left, width, first, format, icon, .. } = place;
    let (width, wide) = (i64::from(width), i64::from(extent.width));
    let start = if first { FIRST.saturating_add(i64::from(icon.width)) } else { MARGIN };
    let room = width.saturating_sub(start).saturating_sub(MARGIN);
    if wide > room || !matches!(format, LEFT | RIGHT) || first && format != LEFT {
        return Err(User32Case::VisibleControlRepaint);
    }
    let x = if format == RIGHT { left.saturating_add(width).saturating_sub(MARGIN).saturating_sub(wide) } else { left.saturating_add(start) };
    Ok(vec![Draw::Text(Point { x, y: centred(place, extent.height) }, text, Ink::System(Color::WindowText), Smoothing::Font)])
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
