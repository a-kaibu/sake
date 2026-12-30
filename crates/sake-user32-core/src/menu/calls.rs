//! メニューの表だけを見るメニューの関数の処理。
//!
//! Windows 実機 (guest/menu.golden・menusep.golden・menuradio.golden・menudefault.golden・menuflag.golden) で測った規則。メニューでない
//! ハンドルは ERROR_INVALID_MENU_HANDLE。

#[cfg(test)]
mod tests;

pub(super) mod edit;
pub mod flagged;
pub mod items;
pub mod names;
pub mod whole;
pub(super) mod query;

pub use self::edit::{create_menu, destroy_menu, get_menu_check_mark_dimensions, is_menu, set_menu_item_bitmaps};
pub use self::query::{check_menu_item, check_menu_radio_item, enable_menu_item, get_menu_default_item, get_menu_item_count, get_menu_item_id, get_menu_state, get_sub_menu, set_menu_default_item};

use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::Menus;
use crate::cases::User32Case;
use crate::text::Text;
use crate::windowmenu::WindowMenus;

/// メニューの関数の借りる状態。
pub struct Menuing<'a> {
    /// メニューの表。
    pub menus: &'a mut Menus,
    /// ウィンドウのメニューの行。
    pub bars: &'a WindowMenus,
}

/// 項目を足し替えるメニューの関数の借りる状態。
pub struct Editing<'a> {
    /// メニューの表。
    pub menus: &'a mut Menus,
    /// ウィンドウのメニューの行。
    pub bars: &'a WindowMenus,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

impl Editing<'_> {
    /// A の関数の文字列の単位。
    ///
    /// # 契約
    /// - 後: 既定のコードページの [`Text::Ansi`] @test(flagged_items_are_added_and_changed)
    const fn ansi(&self) -> Text {
        Text::Ansi(self.code_page)
    }
}

/// 項目が無いときと、番号を答えないときの答え。
const MISSING: u32 = u32::MAX;

/// 扱わない使い方で止める。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// メニューでないハンドルの答え `value`。
const fn not_menu(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::fail(sake_winapi::error::WinError::INVALID_MENU_HANDLE, value))
}
