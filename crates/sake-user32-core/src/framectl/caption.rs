//! DrawFrameControl のキャプションのボタン (DFC_CAPTION の閉じる・最小化・最大化・元に戻す・ヘルプ) の記号 (Windows 実機
//! guest/drawcaption.golden)。面は押しボタンと同じで、その後に記号を塗る。
//!
//! - 記号は短い辺ごとの絵で、矩形の中ほどの正方形 (端数は切り捨て) に置く。短い辺が 5 未満なら無い。
//! - 押し・無効・熱いの塗り方はスクロールの矢印と同じ。

use super::captions::{CLOSE, HELP, MAXIMIZE, MINIMIZE, RESTORE};

/// 測った幅と高さの一番大きいもの。
pub(super) const MOST_SPAN: i32 = 22;
/// 記号がある短い辺の一番小さいもの。
const LEAST_SIDE: i32 = 5;

/// キャプションのボタンの記号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// DFCS_CAPTIONCLOSE。
    Close,
    /// DFCS_CAPTIONMIN。
    Minimize,
    /// DFCS_CAPTIONMAX。
    Maximize,
    /// DFCS_CAPTIONRESTORE。
    Restore,
    /// DFCS_CAPTIONHELP。
    Help,
}

/// `rect` (左・上・右・下) に置く記号の画素の矩形。測った大きさより大きければ `None`。
pub(super) fn symbol(button: Button, rect: [i32; 4]) -> Option<Vec<[i32; 4]>> {
    let [left, top, right, bottom] = rect;
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    if width.max(height) > MOST_SPAN {
        return None;
    }
    let side = width.min(height);
    if side < LEAST_SIDE {
        return Some(Vec::new());
    }
    let table = match button {
        Button::Close => &CLOSE,
        Button::Minimize => &MINIMIZE,
        Button::Maximize => &MAXIMIZE,
        Button::Restore => &RESTORE,
        Button::Help => &HELP,
    };
    let art = table.get(usize::try_from(side.saturating_sub(LEAST_SIDE)).ok()?)?;
    let x = left.saturating_add(width.saturating_sub(side) / 2);
    let y = top.saturating_add(height.saturating_sub(side) / 2);
    Some(art.ink(x, y))
}
