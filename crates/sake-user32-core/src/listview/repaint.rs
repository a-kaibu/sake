//! 画面に出した一覧の描き直しを求める所 (Windows 実機 guest/listshow.golden の keys・edits・refill)。
//!
//! - 状態の変わった項目は、その行のクライアントの幅の全体。
//! - 文字か像の変わった枡は、その枡だけ。
//! - 足した項目は、その行から下の全体。
//! - 全ての項目を消すと、クライアントの全体。
//! - 描くときは、更新の領域に掛かる行の全ての列を、更新の領域で切り抜いて描く。

use sake_geom::Size;
use sake_save::Save;
use sake_raster::gdi::region::Area;

use super::items_face::{Cell, Painting};
use super::state::ListView;
use crate::cases::User32Case;

#[cfg(test)]
mod tests;

/// 画面の絵が古くなった所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stale {
    /// 一つの枡。
    Cell(Cell),
    /// 項目の行。
    Row(u32),
    /// 項目の行と、その下の全体。
    From(u32),
    /// クライアントの全体。
    All,
}

/// WM_SETREDRAW の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum Redraw {
    /// 変わった所をすぐ描き直しに回す。
    #[default]
    On,
    /// 描き直しを止めていて、その間に古くなった所を覚える。
    Off(Vec<Stale>),
}

/// WM_SETREDRAW TRUE の時に待っている更新の領域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// 無い。
    Nothing,
    /// クライアントの全体。
    Whole,
    /// 一部。
    Part,
}

/// WM_SETREDRAW TRUE でする事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    /// 更新の領域に足す所。
    pub stale: Vec<Stale>,
    /// その場で描くか。
    pub paint: bool,
}

/// 止めている間に `stale` が古くなった一覧の描き直しを始める。
///
/// # 契約
/// - 拒む: 一部の更新の領域を待つ間に古くなった所がある場合と、更新の領域が無いのに行の追加や全消去があった場合は描き方を測っていないので `VisibleControlRepaint` @test(resuming_paints_only_changed_rows)
/// - 後: 何も古くなければ何もしない。全体を待っていれば後の WM_PAINT に任せる。何も待っていなければ古い行をその場で描く @test(resuming_paints_only_changed_rows) @test(sake::guests listredraw::the_default_host_matches_windows)
pub fn resumed(stale: Vec<Stale>, waiting: Waiting) -> Result<Resumed, User32Case> {
    let nothing = Resumed { stale: Vec::new(), paint: false };
    if stale.is_empty() || waiting == Waiting::Whole {
        return Ok(nothing);
    }
    let mut rows = waiting == Waiting::Nothing;
    for part in &stale {
        rows = rows && matches!(part, Stale::Row(_) | Stale::Cell(_));
    }
    if rows { Ok(Resumed { stale, paint: true }) } else { Err(User32Case::VisibleControlRepaint) }
}

/// 描き直しを止めて全体の描き直しを待つ一覧なら、後でまとめて描くので受けるメッセージ: LVM_ENSUREVISIBLE、LVM_DELETECOLUMN、
/// LVM_SETITEMCOUNT、LVM_SORTITEMS、LVM_SETCOLUMNORDERARRAY、LVM_INSERTCOLUMNA、LVM_INSERTCOLUMNW。
///
/// # 契約
/// - 後: 上のメッセージは真 @test(a_deferred_message_is_not_taken_otherwise)
#[must_use]
pub const fn deferred(message: u32) -> bool {
    matches!(message, 0x1013 | 0x101B | 0x101C | 0x102F | 0x1030 | 0x103A | 0x1061)
}

/// 見える一覧が、絵の変わるメッセージのうち描き直せるもの。
///
/// WM_SETREDRAW、WM_KEYDOWN、WM_KEYUP、WM_CHAR、LVM_SETITEMA、LVM_INSERTITEMA、
/// LVM_DELETEALLITEMS、LVM_SETITEMSTATE、LVM_SETITEMTEXTA、LVM_SETITEMW、LVM_INSERTITEMW、LVM_SETITEMTEXTW、LVM_ENSUREVISIBLE ([`ListView::ensure`])。
///
/// # 契約
/// - 後: 上のメッセージは真 @test(a_repainted_message_is_not_one_that_keeps_the_picture)
#[must_use]
pub const fn repaints(message: u32) -> bool {
    matches!(message, 0x000B | 0x0100..=0x0102 | 0x1006 | 0x1007 | 0x1009 | 0x1013 | 0x102B | 0x102E | 0x104C | 0x104D | 0x1074)
}

/// LVM_ENSUREVISIBLE の問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ensuring {
    /// 項目の番号。
    pub item: u32,
    /// クライアントの高さ。
    pub height: u32,
    /// 一覧が画面に出ているか。
    pub visible: bool,
}

impl ListView {
    /// 項目が見えるように先頭の行を置いて真。無い項目は何も変えず偽。画面に出して描き直している一覧は、動かさなくて済む項目なら
    /// 何も描き直さない (guest/listensure.golden)。
    ///
    /// # 契約
    /// - 拒む: 画面に出して描き直している一覧の先頭の行を動かすものは `VisibleControlRepaint`
    /// - 後: 項目が見える先頭の行 @test(a_shown_list_never_scrolls)
    pub fn ensure(&mut self, Ensuring { item, height, visible }: Ensuring) -> Result<bool, User32Case> {
        if self.row(item).is_none() {
            return Ok(false);
        }
        let view = self.view(height);
        let top = view.shown(item);
        if visible && self.redraw == Redraw::On && top != view.top {
            return Err(User32Case::VisibleControlRepaint);
        }
        self.top = Some(top);
        Ok(true)
    }
}

/// 項目の状態が `before` から `after` に変わって古くなる所。
///
/// # 契約
/// - 後: 全ての項目が無くなれば全体、減れば残りの次の行から下、他は状態の違う行 @test(only_the_changed_rows_are_stale)
#[must_use]
pub fn changed(before: &[u32], after: &[u32]) -> Vec<Stale> {
    if after.len() < before.len() {
        return vec![match u32::try_from(after.len()) {
            Ok(0) | Err(_) => Stale::All,
            Ok(first) => Stale::From(first),
        }];
    }
    let mut rows = Vec::new();
    for (item, (was, is)) in (0u32..).zip(before.iter().zip(after)) {
        if was != is {
            rows.push(Stale::Row(item));
        }
    }
    rows
}

impl ListView {
    /// 大きさ `client` のクライアントの中の、古くなった所 `stale` の長方形。クライアントに見えない所は `None`。
    ///
    /// # 契約
    /// - 後: 空でなく、クライアントの中の長方形 @test(a_stale_area_stays_inside_the_client)
    #[must_use]
    pub fn stale_area(&self, client: Size<u32>, stale: Stale) -> Option<Area> {
        let (width, height) = (i64::from(client.width), i64::from(client.height));
        let view = self.view(client.height);
        let top = |item: u32| (item >= view.top).then(|| i64::from(view.row_top(item)));
        let line = i64::from(self.line);
        let area = match stale {
            Stale::All => Area { left: 0, top: 0, right: width, bottom: height },
            Stale::Row(item) => {
                let top = top(item)?;
                Area { left: 0, top, right: width, bottom: top.saturating_add(line) }
            }
            Stale::From(item) => Area { left: 0, top: top(item.max(view.top))?, right: width, bottom: height },
            Stale::Cell(Cell { item, column }) => {
                let at = usize::try_from(column).ok()?;
                let left = self.columns.iter().take(at).fold(0_i64, |sum, column| sum.saturating_add(i64::from(column.width)));
                let right = left.saturating_add(i64::from(self.columns.get(at)?.width));
                let top = top(item)?;
                Area { left, top, right, bottom: top.saturating_add(line) }
            }
        };
        let inside = Area { left: area.left, top: area.top, right: area.right.min(width), bottom: area.bottom.min(height) };
        (inside.left < inside.right && inside.top < inside.bottom).then_some(inside)
    }

    /// 枡 `cells` のうち、行が更新の領域 `update` に掛かるもの。
    ///
    /// # 契約
    /// - 後: 行の上下の範囲がどれかの長方形と重なる枡を、元の順に @test(only_the_rows_in_the_update_are_repainted)
    #[must_use]
    pub fn repainted(&self, mut cells: Vec<Cell>, painting: Painting, update: &[Area]) -> Vec<Cell> {
        let view = self.view(painting.height);
        let line = i64::from(self.line);
        cells.retain(|cell| {
            let top = i64::from(view.row_top(cell.item));
            update.iter().any(|area| area.top < top.saturating_add(line) && area.bottom > top)
        });
        cells
    }
}
