//! ポップアップの画面の上の場所と、TrackPopupMenu の引数と、項目の名前の下線の文字。

use sake_geom::{Point, Rect, Size};

use super::{Across, Anchor, Down, Layout};

/// TPM_RIGHTBUTTON (左のボタンの追跡は変わらない)。
const TPM_RIGHTBUTTON: u32 = 0x0002;
/// TPM_RIGHTALIGN。
const TPM_RIGHTALIGN: u32 = 0x0008;
/// TPM_BOTTOMALIGN。
const TPM_BOTTOMALIGN: u32 = 0x0020;
/// TPM_NONOTIFY。
const TPM_NONOTIFY: u32 = 0x0080;
/// TPM_RETURNCMD。
const TPM_RETURNCMD: u32 = 0x0100;
/// 扱う旗の全て (TPM_LEFTALIGN・TPM_TOPALIGN・TPM_LEFTBUTTON は 0)。
const FLAGS: u32 = TPM_RIGHTBUTTON | TPM_RIGHTALIGN | TPM_BOTTOMALIGN | TPM_NONOTIFY | TPM_RETURNCMD;

/// WM_MENUSELECT に載せる項目の状態: MFS_GRAYED・MFS_DISABLED・MFS_CHECKED。
const SELECTED: u32 = 0x0001 | 0x0002 | 0x0008;

/// 項目の状態 (MFS_*) のうち、追跡が読むもの (灰色・無効・印)。
#[must_use]
pub const fn select_state(state: u32) -> u32 {
    state & SELECTED
}

/// TPM_VERTICAL (TrackPopupMenuEx が避ける長方形から動かす向き)。
pub const TPM_VERTICAL: u32 = 0x0040;

/// 構造体の 20 バイトを 4 バイトずつの 5 つの符号つきの語にする。
#[must_use]
pub const fn words(bytes: [u8; 20]) -> [i32; 5] {
    let [a0, a1, a2, a3, b0, b1, b2, b3, c0, c1, c2, c3, d0, d1, d2, d3, e0, e1, e2, e3] = bytes;
    [i32::from_le_bytes([a0, a1, a2, a3]), i32::from_le_bytes([b0, b1, b2, b3]), i32::from_le_bytes([c0, c1, c2, c3]), i32::from_le_bytes([d0, d1, d2, d3]), i32::from_le_bytes([e0, e1, e2, e3])]
}

/// TrackPopupMenu の旗と点の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 置くときの指定。
    pub anchor: Anchor,
    /// 持ち主へ WM_ENTERMENULOOP などを送る (TPM_NONOTIFY が無い)。
    pub notify: bool,
    /// 選んだ番号を戻り値にする (TPM_RETURNCMD)。
    pub returning: bool,
}

/// TrackPopupMenu の旗 `flags` と点 `at` の意味。扱わない旗があれば `None`。
#[must_use]
pub const fn request(flags: u32, at: Point<i32>) -> Option<Request> {
    if flags & !FLAGS != 0 {
        return None;
    }
    let across = if flags & TPM_RIGHTALIGN != 0 { Across::Right } else { Across::Left };
    let down = if flags & TPM_BOTTOMALIGN != 0 { Down::Bottom } else { Down::Top };
    Some(Request { anchor: Anchor { at, across, down }, notify: flags & TPM_NONOTIFY == 0, returning: flags & TPM_RETURNCMD != 0 })
}

/// TrackPopupMenuEx の旗 `flags` と点 `at` の意味。TPM_VERTICAL の他は [`request`] と同じ。
///
/// # 契約
/// - 後: TPM_VERTICAL を除いた旗の [`request`] @test(the_vertical_flag_only_picks_the_direction)
#[must_use]
pub const fn request_ex(flags: u32, at: Point<i32>) -> Option<Request> {
    request(flags & !TPM_VERTICAL, at)
}

/// 避ける長方形から縦に動かす (TPM_VERTICAL)。
#[must_use]
pub const fn vertical(flags: u32) -> bool {
    flags & TPM_VERTICAL != 0
}

/// ウィンドウの左上 `origin` からの長方形 `row` の、画面の座標。
#[must_use]
pub const fn on_screen(origin: Point<i32>, row: Rect<i32>) -> Rect<i32> {
    Rect { left: origin.x.saturating_add(row.left), top: origin.y.saturating_add(row.top), right: origin.x.saturating_add(row.right), bottom: origin.y.saturating_add(row.bottom) }
}

/// 項目 `row` を押す点 (長方形の中央、画面の座標)。
#[must_use]
pub const fn press_point(origin: Point<i32>, row: Rect<i32>) -> Point<i32> {
    let item = on_screen(origin, row);
    Point { x: item.left.midpoint(item.right), y: item.top.midpoint(item.bottom) }
}

/// メニューの行のあるウィンドウの形。
#[derive(Clone, Copy, Debug)]
pub struct Framed {
    /// ウィンドウの長方形 (画面の座標)。
    pub frame: Rect<i32>,
    /// クライアントの長方形 (画面の座標)。
    pub client: Rect<i32>,
    /// 枠の左右の太さ。
    pub border: i32,
    /// 上の枠 (題名の欄を含む) の高さ。
    pub top: i32,
}

impl Framed {
    /// メニューの行: 枠の左右の内側で、上の枠の下からクライアントの上まで (画面の座標)。
    #[must_use]
    pub const fn menu_row(self) -> Rect<i32> {
        Rect { left: self.frame.left.saturating_add(self.border), top: self.frame.top.saturating_add(self.top), right: self.frame.right.saturating_sub(self.border), bottom: self.client.top }
    }
}

impl Layout {
    /// 見せたウィンドウの長方形 `window` と項目の長方形 `rows` からの並び。
    #[must_use]
    pub const fn of(window: Rect<i32>, rows: Vec<Rect<i32>>) -> Self {
        let size = Size { width: window.right.saturating_sub(window.left), height: window.bottom.saturating_sub(window.top) };
        Self { size, rows }
    }
}

/// 名前 `text` (UTF-16) の下線の印の次の文字 (ASCII は大文字)。`&&` は `&` の字で、印ではない。
#[must_use]
pub fn mnemonic(text: &[u16]) -> Option<u16> {
    let mut marked = false;
    for &unit in text {
        if marked && unit != u16::from(b'&') {
            return Some(match u8::try_from(unit) {
                Ok(byte) => u16::from(byte.to_ascii_uppercase()),
                Err(std::num::TryFromIntError { .. }) => unit,
            });
        }
        marked = !marked && unit == u16::from(b'&');
    }
    None
}

#[cfg(test)]
mod tests;
