//! メニューの集まり [`Menus`] — ハンドルの発行と、項目を問い・足し・消し・壊す操作。

use super::{Item, Menu, Target};
use std::collections::BTreeMap;

/// 最初のハンドル (ウィンドウ・アイコン・カーソル・アクセラレータの並びと重ならない奇数)。
const FIRST_MENU: u32 = 0x0007_0001;
/// ハンドルの間隔。
const STEP: u32 = 2;

/// そのハンドルはメニューでない (メニューを問う操作が拒んだ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotMenu;

/// メニューの集まり。
#[derive(Debug, Default)]
pub struct Menus {
    menus: BTreeMap<u32, Menu>,
    next: u32,
    /// プロセスでウィンドウの枠を変えた (SetMenu・DrawMenuBar) か (Windows 実機: プロセスで最初に枠を変える SetMenu・
    /// DrawMenuBar は最後のエラーを 0 にする。guest/setmenuerr.golden・killmenu.golden・menuicon.golden)。
    pub framed_once: bool,
}

impl Menus {
    /// メニューを新しいハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None` で何も変えない
    /// - 後: FIRST_MENU から STEP ずつの、前に返していないハンドル @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.menus, self.next
    pub(super) fn insert(&mut self, menu: Menu) -> Option<u32> {
        let handle = if self.next == 0 { FIRST_MENU } else { self.next };
        self.next = handle.checked_add(STEP)?;
        self.menus.insert(handle, menu);
        Some(handle)
    }

    /// ハンドルのメニュー。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 生きているメニューなら、その項目 @test(sake::guests menu::the_default_host_matches_windows)
    #[must_use]
    pub fn get(&self, handle: u32) -> Option<&Menu> {
        self.menus.get(&handle)
    }

    /// メニュー `handle` の位置 `position` の項目の行き先。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 範囲の中の位置の項目の行き先か、範囲の外 (負の位置も) の `None` @test(sake::guests menu::the_default_host_matches_windows)
    pub fn target(&self, handle: u32, position: u32) -> Result<Option<Target>, NotMenu> {
        let menu = self.menus.get(&handle).ok_or(NotMenu)?;
        Ok(usize::try_from(position.cast_signed()).ok().and_then(|index| menu.items.get(index)).map(|item| item.target))
    }

    /// メニュー `handle` から番号 `id` の項目を探す (MF_BYCOMMAND)。位置の順に見て、サブメニューの項目はその中を先に
    /// 探す (guest/menustate.golden の dup の行: ポップアップの中の項目が、後の最上段の同じ番号の項目より先)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 見つかれば項目を持つメニューのハンドルと位置、無ければ `None` @test(sake::guests menustate::the_default_host_matches_windows)
    pub fn find_command(&self, handle: u32, id: u16) -> Result<Option<(u32, usize)>, NotMenu> {
        self.menus.get(&handle).ok_or(NotMenu)?;
        let mut pending = vec![(handle, 0usize)];
        while let Some((at, index)) = pending.pop() {
            let Some(item) = self.menus.get(&at).and_then(|menu| menu.items.get(index)) else { continue };
            pending.push((at, index.saturating_add(1)));
            match item.target {
                Target::Command(found) if found == id => return Ok(Some((at, index))),
                Target::Command(_) => {}
                Target::Popup(sub) => pending.push((sub, 0)),
            }
        }
        Ok(None)
    }

    /// メニューの行として計っていない最上段の項目があるか (並べ直すと WM_UAHMEASUREMENUITEM を送る)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 計っていない最上段の項目があれば `Some(true)` @test(sake::guests setmenuerr::the_default_host_matches_windows)
    #[must_use]
    pub fn unmeasured(&self, handle: u32) -> Option<bool> {
        Some(self.menus.get(&handle)?.items.iter().any(|item| !item.measured))
    }

    /// ハンドルのメニュー (書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 生きているメニュー @test(sake::guests setmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    pub fn get_mut(&mut self, handle: u32) -> Option<&mut Menu> {
        self.menus.get_mut(&handle)
    }

    /// メニュー `handle` の位置 `index` の項目 (書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと範囲の外の位置は `None`
    /// - 後: その項目 @test(sake::guests menustate::the_default_host_matches_windows)
    /// - 変える: self.menus
    pub fn item_mut(&mut self, handle: u32, index: usize) -> Option<&mut Item> {
        self.menus.get_mut(&handle)?.items.get_mut(index)
    }

    /// メニュー `handle` の位置 `index` (範囲の外なら最後) に項目を差し込む (InsertMenuItemA)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None` で何も変えない
    /// - 後: 位置が項目の数より小さければその前に、他は最後に項目を足して `Some(())` @test(sake::guests insertmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    pub fn insert_item(&mut self, handle: u32, index: usize, item: Item) -> Option<()> {
        let menu = self.menus.get_mut(&handle)?;
        let at = index.min(menu.items.len());
        menu.items.insert(at, item);
        Some(())
    }

    /// メニュー `handle` の、番号 `id` の項目 ([`Menus::find_command`] と同じ順で最初のもの) を消す (DeleteMenu の MF_BYCOMMAND)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: その番号の項目があれば最初のものを消して `Some(true)`、無ければ何も変えずに `Some(false)` @test(the_delphiapp_scenario_translated_matches_windows)
    /// - 変える: self.menus
    pub fn delete_command(&mut self, handle: u32, id: u16) -> Option<bool> {
        let Some((owner, at)) = self.find_command(handle, id).ok()? else {
            return Some(false);
        };
        let removed = self.menus.get_mut(&owner).filter(|menu| at < menu.items.len()).map(|menu| menu.items.remove(at));
        Some(removed.is_some())
    }

    /// メニュー `handle` の位置 `index` の項目を消す (DeleteMenu の MF_BYPOSITION)。ポップアップの項目なら、そのサブメニューを
    /// (入れ子まで) 壊す (Windows 実機 guest/killmenu.golden の pos.popup7.sub・pos.popup7.nested)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 範囲の内の位置なら項目を消し (サブメニューも壊して) `Some(true)`、範囲の外なら何も変えずに `Some(false)` @test(sake::guests killmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    pub fn delete_position(&mut self, handle: u32, index: usize) -> Option<bool> {
        let menu = self.menus.get_mut(&handle)?;
        if index >= menu.items.len() {
            return Some(false);
        }
        let removed = menu.items.remove(index);
        if let Target::Popup(sub) = removed.target {
            self.destroy(sub);
        }
        Some(true)
    }

    /// メニューとそのサブメニューを (入れ子まで) 壊す。
    ///
    /// # 契約
    /// - 後: `handle` と、そこから辿れるサブメニューを全て忘れる。無いハンドルは何もしない @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.menus
    pub fn destroy(&mut self, handle: u32) {
        let mut pending = vec![handle];
        while let Some(handle) = pending.pop() {
            let Some(menu) = self.menus.remove(&handle) else { continue };
            for item in menu.items {
                if let Target::Popup(sub) = item.target {
                    pending.push(sub);
                }
            }
        }
    }
}

