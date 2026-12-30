//! システムメニューの項目と、ウィンドウごとに作ったシステムメニュー。

pub mod calls;
#[cfg(kani)]
mod proofs;

use core::num::NonZeroU32;

use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::item::{Fields, Item, Kind};
use super::{Menu, Menus};

/// 実機のシステムメニューの項目の ID (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE)。
pub const SYSTEM_ITEMS: [u32; 7] = [0xF120, 0xF010, 0xF000, 0xF020, 0xF030, 0, 0xF060];
/// Windows の絵 (HBMMENU_POPUP_*) のついたシステムメニューの項目 (SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE)。
const PICTURED: [u32; 4] = [0xF120, 0xF020, 0xF030, 0xF060];
/// 番号 `id` のシステムメニューの項目 (0 は区切り)。
///
/// # 契約
/// - 後: 0 は灰色で選べない区切り (GetMenuState 0x803)。SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE は Windows の絵のついた項目 (0x20000000)、他は印の無い項目 (guest/sysmenuthick.golden) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @kani(user_system_menu_items)
#[must_use]
pub fn system_item(id: u32) -> Item {
    if id == 0 {
        return Item::new(Fields { kind: Some(Kind::SEPARATOR), ..Fields::default() });
    }
    Item { id, picture: PICTURED.contains(&id), ..Item::default() }
}

/// システムメニューと、それを位置 0 のポップアップに持つメニュー (アクセラレータの WM_INITMENU が伝える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct MadeSystemMenu {
    /// 7 つの項目のメニュー (GetSystemMenu の答え)。
    pub menu: NonZeroU32,
    /// `menu` だけを項目に持つメニュー。
    pub bar: NonZeroU32,
}

impl Menus {
    /// GetSystemMenu をまだ呼んでいないウィンドウがどれも使う、初めのシステムメニュー (最初に要るときに作る)。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 何度呼んでも同じシステムメニュー @test(a_window_takes_its_system_menu_with_it)
    pub fn shared_system(&mut self) -> Option<MadeSystemMenu> {
        if let Some(made) = self.first_system {
            return Some(made);
        }
        let made = insert_system_menu(self)?;
        self.first_system = Some(made);
        Some(made)
    }

    /// ウィンドウ `hwnd` が GetSystemMenu で作ったメニュー。
    #[must_use]
    pub fn system_of(&self, hwnd: Hwnd) -> Option<MadeSystemMenu> {
        self.systems.get(&hwnd).copied()
    }

    /// `menu` が、いずれかのウィンドウの GetSystemMenu で作ったメニューか。
    #[must_use]
    pub fn is_system(&self, menu: u32) -> bool {
        self.systems.values().any(|made| made.menu.get() == menu)
    }

    /// GetSystemMenu で作った `made` を、ウィンドウ `hwnd` のものにする。
    pub fn give_system(&mut self, hwnd: Hwnd, made: MadeSystemMenu) {
        self.systems.insert(hwnd, made);
    }

    /// ウィンドウ `hwnd` が GetSystemMenu で作ったメニューを、それを持つメニューと共に壊す。
    ///
    /// # 契約
    /// - 後: `hwnd` の作ったメニューとそれを持つメニューが無い。作っていなければ何も変えない @test(a_window_takes_its_system_menu_with_it)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub fn destroy_system(&mut self, hwnd: Hwnd) {
        if let Some(made) = self.systems.remove(&hwnd) {
            self.destroy(made.bar.get());
        }
    }
}

/// 実機の 7 つの項目のシステムメニューを作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 新しいシステムメニューと、それを持つメニュー @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 失敗: 変えうる menus — 項目のメニューを作った後で止まる
#[flux_rs::spec(fn(&mut Menus) -> Option<MadeSystemMenu>)]
pub fn insert_system_menu(menus: &mut Menus) -> Option<MadeSystemMenu> {
    let items = SYSTEM_ITEMS.iter().map(|&id| system_item(id)).collect();
    let menu = menus.insert(Menu { items, ..Menu::default() })?;
    let popup = Item { id: menu.get(), sub: Some(menu.get()), ..Item::default() };
    let bar = menus.insert(Menu { items: vec![popup], ..Menu::default() })?;
    Some(MadeSystemMenu { menu, bar })
}
