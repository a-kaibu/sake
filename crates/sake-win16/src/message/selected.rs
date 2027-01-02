//! `WM_MENUSELECT` のサブメニューの指し方。
//!
//! サブメニューを選んだ知らせの wParam は、32 ビットではメニューの中の位置、16 ビットではサブメニューのハンドル
//! (Windows 3.1 と Win32 の SDK の `WM_MENUSELECT`)。

use sake_save::Save;

use super::Wide;
use crate::layout::halves;

/// `WM_MENUSELECT` の番号。
const MENU_SELECT: u32 = 0x011F;
/// 選んだ項目がサブメニューを開く (`MF_POPUP`)。
const POPUP: u16 = 0x0010;
/// メニューが閉じた知らせの旗。全てのビットが立つので `MF_POPUP` もあるが、項目は無い。
const CLOSED: u16 = 0xFFFF;

/// メニュー `menu` (32 ビットのハンドル) の `position` 番目の項目が開くサブメニュー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Submenu {
    /// 項目があるメニュー。
    pub menu: u32,
    /// 項目の位置。
    pub position: u16,
}

/// サブメニューの項目の位置とハンドルの対応。
pub trait Popups {
    /// `at` のサブメニューの 32 ビットのハンドル。
    fn popup(&self, at: Submenu) -> Option<u32>;

    /// サブメニュー `popup` (32 ビットのハンドル) の項目の位置。
    fn position(&self, popup: u32) -> Option<u16>;
}

/// 32 ビットの形の `from` がサブメニューを選んだ知らせなら、そのサブメニュー。
///
/// # 契約
/// - 後: `WM_MENUSELECT` で、旗が `MF_POPUP` を持ち、閉じた知らせでなく、メニューがあるときだけ `Some` @test(only_a_chosen_popup_names_a_submenu)
#[must_use]
pub fn submenu_of(from: Wide) -> Option<Submenu> {
    let (position, flags) = halves(from.word);
    let chosen = from.message == MENU_SELECT && flags != CLOSED && flags & POPUP != 0 && from.long != 0;
    chosen.then_some(Submenu { menu: from.long, position })
}

/// 16 ビットの旗 `flags` がサブメニューを選んだ知らせのものか。
pub(super) const fn opens_popup(flags: u16) -> bool {
    flags != CLOSED && flags & POPUP != 0
}
