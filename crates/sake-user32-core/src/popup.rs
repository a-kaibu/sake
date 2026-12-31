//! 開いたメニューのウィンドウの大きさと、項目の場所と、置く位置。
//!
//! 全て CI の Windows の記録 (`track/record.txt` と guest/menudraw.c) の値で、枠は 3 画素、項目の高さは 22、区切りは 9 で、
//! 幅は一番広い名前の幅と一番広いアクセラレータの幅の和に 98 を足したもの (システムメニューは名前の左に絵があり、100)。
//! 名前の幅はメニューの書体の描く文字の幅である。

mod paint;
mod screen;
#[cfg(test)]
mod tests;
pub mod exclude;

use sake_geom::{Point, Rect, Size};

pub use self::paint::{Fill, Mark, paint};
pub use self::screen::{Framed, Request, TPM_VERTICAL, mnemonic, on_screen, press_point, request, request_ex, select_state, vertical, words};

/// 枠の太さ。
const BORDER: i32 = 3;
/// 項目の高さ。
const ENTRY: i32 = 22;
/// 区切りの高さ。
const SEPARATOR: i32 = 9;
/// 文字の他の幅。
const MARGINS: i32 = 98;
/// システムメニューの、絵のある分の幅。
const PICTURE: i32 = 2;

/// 並べる一つの項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// 区切り。
    Separator,
    /// 文字の項目。
    Entry {
        /// 名前 (タブの前) の文字の幅。
        name: i32,
        /// タブの後の文字の幅。
        accelerator: Option<i32>,
    },
}

/// メニューの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gutter {
    /// アプリのメニュー。
    Plain,
    /// システムメニュー。
    System,
}

/// 並べた結果。長方形はウィンドウの左上から。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// ウィンドウの大きさ。
    pub size: Size<i32>,
    /// 項目の長方形 (位置の順)。
    pub rows: Vec<Rect<i32>>,
}

/// 項目を上から並べる。大きさが座標に収まらなければ `None`。
#[must_use]
pub fn layout(rows: &[Row], gutter: Gutter) -> Option<Layout> {
    let mut name_width = 0;
    let mut accelerator_width = 0;
    for row in rows {
        match *row {
            Row::Separator => {}
            Row::Entry { name, accelerator } => {
                name_width = name.max(name_width);
                if let Some(accelerator) = accelerator {
                    accelerator_width = accelerator.max(accelerator_width);
                }
            }
        }
    }
    let margins = match gutter {
        Gutter::Plain => MARGINS,
        Gutter::System => MARGINS.checked_add(PICTURE)?,
    };
    let width = name_width.checked_add(accelerator_width)?.checked_add(margins)?;
    let right = width.checked_sub(BORDER)?;
    let mut top = BORDER;
    let mut placed = Vec::with_capacity(rows.len());
    for row in rows {
        let height = match row {
            Row::Separator => SEPARATOR,
            Row::Entry { .. } => ENTRY,
        };
        let bottom = top.checked_add(height)?;
        placed.push(Rect { left: BORDER, top, right, bottom });
        top = bottom;
    }
    Some(Layout { size: Size { width, height: top.checked_add(BORDER)? }, rows: placed })
}

impl Layout {
    /// ウィンドウの左上からの点 `at` にある項目の位置。
    #[must_use]
    pub fn row_at(&self, at: Point<i32>) -> Option<usize> {
        self.rows.iter().position(|row| row.contains(at))
    }

    /// メニューの行の項目の長方形 `item` (画面の座標) から開くポップアップの左上。
    #[must_use]
    pub const fn below(item: Rect<i32>) -> Point<i32> {
        Point { x: item.left, y: item.bottom }
    }

    /// 親のメニューの項目の長方形 `item` (画面の座標) から開くサブメニューの左上。
    #[must_use]
    pub const fn beside(item: Rect<i32>) -> Point<i32> {
        Point { x: item.right.saturating_sub(BORDER), y: item.top.saturating_sub(BORDER) }
    }
}

/// TrackPopupMenu の位置の旗のうち、横の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Across {
    /// TPM_LEFTALIGN。
    Left,
    /// TPM_RIGHTALIGN。
    Right,
}

/// 縦の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Down {
    /// TPM_TOPALIGN。
    Top,
    /// TPM_BOTTOMALIGN。
    Bottom,
}

/// メニューを置くときの指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    /// 指した点。
    pub at: Point<i32>,
    /// 横の揃え方。
    pub across: Across,
    /// 縦の揃え方。
    pub down: Down,
}

/// 画面からはみ出る向きのうち、寄せ方を測っていないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffScreen;

/// 大きさ `menu` のメニューを大きさ `screen` の画面に置く左上。左の端をはみ出せば端に寄せる。
///
/// # Errors
/// 上・右・下の端をはみ出すなら [`OffScreen`] (寄せ方を測っていない)。
pub fn place(anchor: Anchor, menu: Size<i32>, screen: Size<i32>) -> Result<Point<i32>, OffScreen> {
    let x = match anchor.across {
        Across::Left => anchor.at.x,
        Across::Right => anchor.at.x.saturating_sub(menu.width),
    };
    let y = match anchor.down {
        Down::Top => anchor.at.y,
        Down::Bottom => anchor.at.y.saturating_sub(menu.height),
    };
    let x = x.max(0);
    let fits = y >= 0 && x.saturating_add(menu.width) <= screen.width && y.saturating_add(menu.height) <= screen.height;
    if fits { Ok(Point { x, y }) } else { Err(OffScreen) }
}
