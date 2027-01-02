//! DrawFrameControl のメニューの印 (DFC_MENU の矢印・チェック・丸・右向きの矢印) が塗るもの (Windows 実機 guest/drawmenu.golden)。
//!
//! - 矩形を白で塗り、短い辺ごとの絵を黒で置く。システムの色と DC の文字・背景の色によらない。
//! - 絵を置く正方形の上端は (高さ - 短い辺) / 2 下がる。左端は (幅 - 短い辺) / 2 で、短い辺が 12 未満で幅が 12 以上なら
//!   1 画素左。
//! - 絵は矩形の外へはみ出すことがある (一辺 1 と 2)。

use super::menus::{ARROW, BULLET, CHECK, RIGHT};
use super::{Frame, Stamp};

/// 測った幅と高さの一番大きいもの。
pub(super) const MOST_SPAN: i32 = 22;
/// この幅から、短い辺がこれより短い矩形の印は 1 画素左に寄る。
const SHIFT_FROM: i32 = 12;

/// メニューの印の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// DFCS_MENUARROW。
    Arrow,
    /// DFCS_MENUCHECK。
    Check,
    /// DFCS_MENUBULLET。
    Bullet,
    /// DFCS_MENUARROWRIGHT。
    ArrowRight,
}

/// 一辺ごとの絵。
#[derive(Debug)]
pub(super) struct Art {
    /// 正方形の左からの列。
    pub left: i32,
    /// 正方形の上からの行。
    pub top: i32,
    /// 画素の行。`#` が黒。
    pub rows: &'static [&'static str],
}

impl Art {
    /// 左上が `(x, y)` の正方形に置いたときの、黒い画素の横の列の矩形。
    fn ink(&self, x: i32, y: i32) -> Vec<[i32; 4]> {
        let mut runs: Vec<[i32; 4]> = Vec::new();
        for (row, line) in (y.saturating_add(self.top)..).zip(self.rows) {
            for (column, pixel) in (x.saturating_add(self.left)..).zip(line.bytes()) {
                if pixel != b'#' {
                    continue;
                }
                let end = column.saturating_add(1);
                match runs.last_mut() {
                    Some([_, top, right, _]) if *top == row && *right == column => *right = end,
                    Some(_) | None => runs.push([column, row, end, row.saturating_add(1)]),
                }
            }
        }
        runs
    }
}

/// `rect` (左・上・右・下) に描くメニューの印。測った大きさより大きければ `None`。
pub(super) fn frame(mark: Mark, rect: [i32; 4]) -> Option<Frame> {
    let [left, top, right, bottom] = rect;
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let side = width.min(height);
    if side <= 0 {
        return Some(Frame::nothing(rect));
    }
    if width.max(height) > MOST_SPAN {
        return None;
    }
    let table = match mark {
        Mark::Arrow => &ARROW,
        Mark::Check => &CHECK,
        Mark::Bullet => &BULLET,
        Mark::ArrowRight => &RIGHT,
    };
    let art = table.get(usize::try_from(side.saturating_sub(1)).ok()?)?;
    let aside = i32::from(side < SHIFT_FROM && width >= SHIFT_FROM);
    let x = left.saturating_add(width.saturating_sub(side) / 2).saturating_sub(aside);
    let y = top.saturating_add(height.saturating_sub(side) / 2);
    let stamp = Stamp { ground: rect, ink: art.ink(x, y) };
    Some(Frame { stamp: Some(stamp), done: true, ..Frame::nothing(rect) })
}
