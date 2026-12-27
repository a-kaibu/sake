//! メニューの木を辿る操作と、項目を足し・書き換え・外し・壊す操作。

use sake_ordered::BTreeSet;

use super::item::{Fields, Item};
use super::At;
use super::{CommandId, Menus, NotMenu, Target};
use crate::cases::User32Case;

impl Menus {
    /// 番号か位置で指された項目を持つメニューと、その中の位置。
    ///
    /// # 契約
    /// - 拒む: 無い番号・範囲の外 (負も) の位置・メニューでないハンドルは `None`
    /// - 後: 番号なら [`Menus::find_command`] の項目、位置ならその位置の項目 @test(the_menu_functions_agree_with_the_table) @test(sake::guests menusep::the_default_host_matches_windows) @test(sake::guests menuquery::the_default_host_matches_windows)
    #[must_use]
    pub fn locate(&self, menu: u32, at: At) -> Option<(u32, usize)> {
        if !at.by_position {
            return self.find_command(menu, CommandId(at.item)).ok().flatten();
        }
        let index = sake_num::host_len(at.item);
        self.item(menu, index).map(|_| (menu, index))
    }

    /// メニュー `handle` から番号 `id` の項目を探す (MF_BYCOMMAND)。位置の順に見て、サブメニューの項目はその中を先に
    /// 探す (guest/menustate.golden の dup の行: ポップアップの中の項目が、後の最上段の同じ番号の項目より先)。サブメニューの項目
    /// そのものは、同じメニューの後の項目に見つからないときの控えで、控えが並べば最後のもの (guest/menuinfo.golden の dup・twice・nest の行)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 見つかれば項目を持つメニューのハンドルと位置、無ければ `None` @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menuinfo::the_default_host_matches_windows)
    pub fn find_command(&self, handle: u32, CommandId(id): CommandId) -> Result<Option<(u32, usize)>, NotMenu> {
        self.menus.get(&handle).ok_or(NotMenu)?;
        // 見ている途中のメニュー、次に見る位置、そのメニューの控え。
        let mut pending: Vec<(u32, usize, Option<usize>)> = vec![(handle, 0, None)];
        while let Some((at, index, spare)) = pending.pop() {
            let Some(item) = self.menus.get(&at).and_then(|menu| menu.items.get(index)) else {
                match spare {
                    Some(spare) => return Ok(Some((at, spare))),
                    None => continue,
                }
            };
            let next = index.saturating_add(1);
            match item.sub {
                Some(sub) => pending.extend([(at, next, if item.id == id { Some(index) } else { spare }), (sub, 0, None)]),
                None if item.id == id => return Ok(Some((at, index))),
                None => pending.push((at, next, spare)),
            }
        }
        Ok(None)
    }

    /// メニュー `handle` と、そのサブメニュー (入れ子も) の項目の番号。
    ///
    /// # 契約
    /// - 後: 在る番号を重ねずに小さい順に。メニューでないハンドルは空 @test(radio_ranges_stay_in_the_menu_of_the_lowest_id)
    #[must_use]
    pub fn ids(&self, handle: u32) -> BTreeSet<u32> {
        let mut ids = BTreeSet::new();
        let mut pending = vec![handle];
        while let Some(at) = pending.pop() {
            for item in self.menus.get(&at).into_iter().flat_map(|menu| &menu.items) {
                ids.insert(item.id);
                pending.extend(item.sub);
            }
        }
        ids
    }

    /// メニュー `from` から (自分とサブメニューを入れ子まで) 辿ってメニュー `to` に着くか。
    ///
    /// # 契約
    /// - 後: `from` が `to` か、`from` の中のサブメニューのどれかから着けば `true` @test(a_menu_reaches_itself_and_its_submenus)
    #[must_use]
    pub fn reaches(&self, from: u32, Target(to): Target) -> bool {
        let mut pending = vec![from];
        while let Some(at) = pending.pop() {
            if at == to {
                return true;
            }
            pending.extend(self.menus.get(&at).into_iter().flat_map(|menu| &menu.items).filter_map(|item| item.sub));
        }
        false
    }




    /// サブメニュー `sub` を `handle` の項目につなぐと輪になるか。輪があると、項目を探す・壊す繰り返しが終わらない。項目をつなぐ操作は全てここを通る。
    ///
    /// # 契約
    /// - 拒む: `sub` が `handle` か、`handle` を (入れ子まで) 中に持てば `Err` @test(a_submenu_never_holds_itself)
    /// - 後: 他は `Ok(())` @test(a_submenu_never_holds_itself)
    fn holds_itself(&self, handle: u32, sub: Option<u32>) -> Result<(), User32Case> {
        match sub {
            Some(sub) if self.reaches(sub, Target(handle)) => Err(User32Case::SubmenuInsideItself),
            _ => Ok(()),
        }
    }

    /// メニュー `handle` の位置 `index` (範囲の外なら最後) に項目を差し込む (InsertMenuItemA)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと、[`Menus::holds_itself`] の輪を作る項目は `Err` で何も変えない @test(a_submenu_never_holds_itself)
    /// - 後: 位置が項目の数より小さければその前に、他は最後に項目を足して `Ok(())` @test(sake::guests insertmenu::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(a_submenu_never_holds_itself)
    #[flux_rs::spec(fn(&mut Self, u32, usize, Item) -> Result<(), User32Case>)]
    pub fn insert_item(&mut self, handle: u32, index: usize, item: Item) -> Result<(), User32Case> {
        self.holds_itself(handle, item.sub)?;
        let menu = self.menus.get_mut(&handle).ok_or(User32Case::DestroyedMenu)?;
        let at = index.min(menu.items.len());
        menu.items.insert(at, item);
        Ok(())
    }

    /// メニュー `handle` の位置 `index` の項目の欄を書き換える (ModifyMenuA・SetMenuItemInfoA)。別のサブメニューに替えるか外せば、前のものを
    /// (入れ子まで) 壊す (Windows 実機 guest/menuinfo.golden の unlinked.count・menuchange.golden)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドル、範囲の外の位置、[`Menus::holds_itself`] の輪を作るサブメニューは `Err` で何も変えない @test(a_submenu_never_holds_itself)
    /// - 後: その項目は [`Item::apply`] の後のもの、外れた前のサブメニューは無い @test(sake::guests menuchange::the_default_host_matches_windows) @test(sake::guests menuedit::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(a_submenu_never_holds_itself)
    #[flux_rs::spec(fn(&mut Self, u32, usize, Fields) -> Result<(), User32Case>)]
    pub fn change_item(&mut self, handle: u32, index: usize, fields: Fields) -> Result<(), User32Case> {
        self.holds_itself(handle, fields.sub)?;
        let dropped = self.item_mut(handle, index).ok_or(User32Case::DestroyedMenu)?.apply(fields);
        if let Some(sub) = dropped {
            self.destroy(sub);
        }
        Ok(())
    }

    /// メニュー `handle` を項目のサブメニューに持つメニューがあるか。
    ///
    /// # 契約
    /// - 後: どれかの項目のサブメニューが `handle` なら真 @test(destroying_a_system_menu_or_a_submenu_is_refused)
    #[must_use]
    pub fn is_submenu(&self, handle: u32) -> bool {
        self.menus.values().any(|menu| menu.items.iter().any(|item| item.sub == Some(handle)))
    }

    /// メニュー `handle` の位置 `index` の項目を外す。サブメニューは壊さない。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと範囲の外の位置は `None` で何も変えない
    /// - 後: 外した項目 @test(sake::guests formmenu::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, usize) -> Option<Item>)]
    pub fn remove_item(&mut self, handle: u32, index: usize) -> Option<Item> {
        let menu = self.menus.get_mut(&handle).filter(|menu| index < menu.items.len())?;
        Some(menu.items.remove(index))
    }



    /// ウィンドウのメニュー `handle` を壊す (DestroyMenu)。サブメニューも (入れ子まで) 壊し、最上段の項目は行に残す。
    ///
    /// # 契約
    /// - 後: `handle` とサブメニューは [`Menus::get`] から消え、最上段の項目は [`Menus::bar`] に残る。メニューでないハンドルは何もしない @test(a_destroyed_bar_keeps_its_row_until_released) @test(sake::guests formbar::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn destroy_attached(&mut self, handle: u32) {
        let Some(menu) = self.menus.get(&handle).cloned() else { return };
        self.destroy(handle);
        self.kept.insert(handle, menu);
    }


    /// メニューとそのサブメニューを (入れ子まで) 壊す。
    ///
    /// # 契約
    /// - 後: `handle` と、そこから辿れるサブメニューを全て忘れる。無いハンドルは何もしない @test(sake::guests menu::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn destroy(&mut self, handle: u32) {
        let mut pending = vec![handle];
        while let Some(handle) = pending.pop() {
            let Some(menu) = self.menus.remove(&handle) else { continue };
            for item in menu.items {
                pending.extend(item.sub);
            }
        }
    }
}
