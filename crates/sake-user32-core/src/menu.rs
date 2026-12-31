//! メニューの表。項目の欄と書き換えは [`item`]、ハンドルの番号は `handle`、表の上の操作は `tree`・[`whole`]・[`system`]。

pub mod bar;
pub mod calls;
mod handle;
pub mod item;
mod kind;
pub mod load;
pub mod radio;
pub mod system;
pub mod template;
#[cfg(test)]
mod tests;
mod tree;
pub mod whole;
#[cfg(kani)]
mod proofs;

use core::num::NonZeroU32;

use sake_ordered::BTreeMap;
use sake_winapi::args::Flags;
use sake_save::Save;
use sake_winapi::args::Hwnd;

pub use self::bar::Bar;
use self::handle::minted;
pub use self::item::Item;

/// メニュー。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Menu {
    /// 項目 (位置の順)。
    pub items: Vec<Item>,
    /// メニューの行としての状態 (UAHMENU の旗)。
    pub bar: Bar,
    /// メニュー全体の欄 (SetMenuInfo)。
    pub whole: whole::Whole,
}

impl Menu {
    /// GetMenuItemRect が忘れた行を並べ直すときの UAHMENU の旗 (全ての最上段の項目を計った行だけ。計っていない項目のある行を
    /// 並べ直すときの WM_UAHMEASUREMENUITEM は測っていない)。
    ///
    /// # 契約
    /// - 拒む: 計っていない項目があるか、[`Bar::relaid_flags`] の拒む行は `None`
    /// - 後: [`Bar::relaid_flags`] の旗 @test(sake::guests killmenu::the_default_host_matches_windows) @test(only_a_measured_active_laid_out_bar_is_relaid)
    #[must_use]
    #[flux_rs::sig(fn(&Menu) -> Option<u32{v: v == 0x800}>)]
    pub fn relaid_flags(&self) -> Option<u32> {
        if self.items.iter().all(|item| item.measured) { self.bar.relaid_flags() } else { None }
    }
}

/// そのハンドルはメニューでない (メニューを問う操作が拒んだ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotMenu;

/// メニューの集まり。
#[derive(Debug, Default, Save)]
pub struct Menus {
    pub(super) menus: BTreeMap<u32, Menu>,
    /// ウィンドウのメニューのまま DestroyMenu で壊されたメニュー。ハンドルは無効でも、別のメニューに替えるまで行に残る。
    pub(super) kept: BTreeMap<u32, Menu>,
    next: u32,
    /// GetSystemMenu をまだ呼んでいないウィンドウがどれも使う、初めのシステムメニュー ([`system::system_bar`])。
    pub(super) first_system: Option<system::MadeSystemMenu>,
    /// GetSystemMenu で作ったシステムメニュー (作ったウィンドウごと)。
    pub(super) systems: BTreeMap<Hwnd, system::MadeSystemMenu>,
}

/// 探す項目の番号。
#[derive(Clone, Copy, Debug)]
pub struct CommandId(pub u32);

/// 番号か位置で指す項目。
#[derive(Clone, Copy, Debug)]
pub struct At {
    /// 番号か位置。
    pub item: u32,
    /// 位置で指すか。
    pub by_position: bool,
}

impl At {
    /// メニューの関数の旗 `flags` (MF_BYPOSITION) で指す項目 `item`。
    ///
    /// # 契約
    /// - 後: MF_BYPOSITION があれば位置 @test(the_menu_functions_agree_with_the_table)
    #[must_use]
    pub const fn flagged(item: u32, flags: Flags) -> Self {
        Self { item, by_position: flags.0 & MF_BYPOSITION != 0 }
    }
}

/// 位置で項目を探す旗 (MF_BYPOSITION)。
pub const MF_BYPOSITION: u32 = 0x0400;
/// メニューの関数が断る旗のビット (上位の 16 ビット。Windows 実機 guest/menuflag.golden)。
pub const HIGH_FLAGS: u32 = 0xFFFF_0000;

/// 辿って着く先のメニュー。
#[derive(Clone, Copy, Debug)]
pub struct Target(pub u32);

impl Menus {
    /// メニューを新しいハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None` で何も変えない
    /// - 後: FIRST_MENU から STEP ずつの、前に返していないハンドル @test(sake::guests menu::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Menu) -> Option<NonZeroU32>)]
    pub fn insert(&mut self, menu: Menu) -> Option<NonZeroU32> {
        let (handle, next) = minted(self.next)?;
        self.next = next;
        self.menus.insert(handle.get(), menu);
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

    /// メニュー `handle` の位置 `index` の項目。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと範囲の外の位置は `None`
    /// - 後: その項目 @test(sake::guests menu::the_default_host_matches_windows)
    #[must_use]
    pub fn item(&self, handle: u32, index: usize) -> Option<&Item> {
        self.menus.get(&handle)?.items.get(index)
    }

    /// ハンドルのメニュー (書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 生きているメニュー @test(sake::guests setmenu::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Menu>)]
    pub fn get_mut(&mut self, handle: u32) -> Option<&mut Menu> {
        self.menus.get_mut(&handle)
    }

    /// メニュー `handle` の位置 `index` の項目 (書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと範囲の外の位置は `None`
    /// - 後: その項目 @test(sake::guests menustate::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, usize) -> Option<&mut Item>)]
    pub fn item_mut(&mut self, handle: u32, index: usize) -> Option<&mut Item> {
        self.menus.get_mut(&handle)?.items.get_mut(index)
    }

    /// ウィンドウのメニューの行のメニュー。壊されていても、行に残っていればその項目 (Windows 実機 guest/formbar.golden の
    /// draw.destroyed: GetMenuItemCount は -1 でも、DrawMenuBar の後のクライアントは行の下から始まる)。
    ///
    /// # 契約
    /// - 拒む: メニューでなく、行にも残っていないハンドルは `None`
    /// - 後: 生きているメニューか、行に残っているメニュー @test(sake::guests formbar::the_default_host_matches_windows)
    #[must_use]
    pub fn bar(&self, handle: u32) -> Option<&Menu> {
        self.menus.get(&handle).or_else(|| self.kept.get(&handle))
    }

    /// ウィンドウのメニューの行のメニュー ([`Menus::bar`]。書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでなく、行にも残っていないハンドルは `None`
    /// - 後: 生きているメニューか、行に残っているメニュー @test(sake::guests formbar::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Menu>)]
    pub fn bar_mut(&mut self, handle: u32) -> Option<&mut Menu> {
        match self.menus.get_mut(&handle) {
            Some(menu) => Some(menu),
            None => self.kept.get_mut(&handle),
        }
    }

    /// ウィンドウから外れたメニュー `handle` の、行に残っていた項目を忘れる。
    ///
    /// # 契約
    /// - 後: `handle` の残した項目は無い。生きているメニューは変えない @test(a_destroyed_bar_keeps_its_row_until_released)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn release(&mut self, handle: u32) {
        self.kept.remove(&handle);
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
}
