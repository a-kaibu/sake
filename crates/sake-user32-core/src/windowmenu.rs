//! ウィンドウのメニューの行の表。
//!
//! メニューを持つウィンドウは少ないので、ウィンドウごとの記録でなく、ウィンドウをキーにした一つの表に覚える。

#[cfg(test)]
mod tests;


use sake_geom::Rect;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::menu::Menus;

/// ウィンドウのメニューと、並べた最上段の項目。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct WindowMenu {
    /// メニューのハンドル。
    pub handle: u32,
    /// 最上段の項目の長方形 (ウィンドウの左上からの座標)。まだ並べていないか、位置で消して忘れたなら空。
    pub items: Box<[Rect<i32>]>,
}

/// メニューの行を持つウィンドウと、その行。
#[derive(Debug, Default, Save)]
pub struct WindowMenus(BTreeMap<Hwnd, WindowMenu>);

impl WindowMenus {
    /// `hwnd` のメニューの行。
    ///
    /// # 契約
    /// - 後: [`WindowMenus::put`] で置いた行。置いていないか外していれば `None` @test(the_rows_follow_a_map)
    #[must_use]
    pub fn of(&self, hwnd: Hwnd) -> Option<&WindowMenu> {
        self.0.get(&hwnd)
    }

    /// `hwnd` にメニューの行があるか。
    ///
    /// # 契約
    /// - 後: [`WindowMenus::of`] が行を返せば真 @test(the_rows_follow_a_map)
    #[must_use]
    pub fn has(&self, hwnd: Hwnd) -> bool {
        self.0.contains_key(&hwnd)
    }

    /// `hwnd` のメニューのハンドル。
    ///
    /// # 契約
    /// - 後: 行のハンドル。行が無ければ `None` @test(the_rows_follow_a_map)
    #[must_use]
    pub fn handle(&self, hwnd: Hwnd) -> Option<u32> {
        self.of(hwnd).map(|placed| placed.handle)
    }

    /// ウィンドウ `hwnd` にメニューの行が見えるか。項目の無いメニューは行を作らない (Windows 実機 guest/vclform.golden の
    /// nccreate.setmenu.empty・menu.empty: クライアントは題名の欄のすぐ下から始まり、WM_UAHINITMENU も来ない)。
    ///
    /// # 契約
    /// - 後: 行のメニューがあって項目があれば真。壊されたメニューも、行に残した項目があれば真 @test(a_row_shows_only_when_its_menu_has_items) @test(sake::guests vclform::the_default_host_matches_windows) @test(sake::guests formbar::the_default_host_matches_windows)
    #[must_use]
    pub fn drawn(&self, menus: &Menus, hwnd: Hwnd) -> bool {
        self.handle(hwnd).is_some_and(|menu| menus.bar(menu).is_some_and(|found| !found.items.is_empty()))
    }

    /// どれかのウィンドウがメニュー `menu` を行に持つか。
    ///
    /// # 契約
    /// - 後: ハンドルが `menu` の行があれば真 @test(the_rows_follow_a_map)
    #[must_use]
    pub fn holds(&self, menu: u32) -> bool {
        self.0.values().any(|placed| placed.handle == menu)
    }

    /// `hwnd` の行を、まだ並べていないメニュー `menu` の行にする (`None` なら外す)。
    ///
    /// # 契約
    /// - 後: 前の行のメニューのハンドルを返し、`hwnd` の行だけが替わる @test(the_rows_follow_a_map)
    #[must_use]
    pub fn put(&mut self, hwnd: Hwnd, menu: Option<u32>) -> Option<u32> {
        let before = match menu {
            Some(handle) => self.0.insert(hwnd, WindowMenu { handle, items: Box::default() }),
            None => self.0.remove(&hwnd),
        };
        before.map(|placed| placed.handle)
    }

    /// `hwnd` の行に、並べた項目の長方形を覚える。
    ///
    /// # 契約
    /// - 後: 行があれば項目が `items` になる。行が無ければ何も変えない @test(the_rows_follow_a_map)
    pub fn lay(&mut self, hwnd: Hwnd, items: Box<[Rect<i32>]>) {
        if let Some(placed) = self.0.get_mut(&hwnd) {
            placed.items = items;
        }
    }

    /// メニュー `menu` を行に持つ全てのウィンドウの、並べた項目を忘れる。
    ///
    /// # 契約
    /// - 後: ハンドルが `menu` の行の項目が空になり、他の行は変わらない @test(the_rows_follow_a_map)
    pub fn forget_layout(&mut self, menu: u32) {
        for (_, placed) in &mut self.0 {
            if placed.handle == menu {
                placed.items = Box::default();
            }
        }
    }
}
