//! 資源のメニューと、ウィンドウのメニューの行: LoadMenuA・GetMenuItemCount・GetSubMenu・GetMenuItemID・GetMenuItemRect と、
//! メニューつきのウィンドウの WM_NCCALCSIZE の既定の処理 (WM_UAHINITMENU・WM_UAHMEASUREMENUITEM を送って行を並べる)。
//!
//! 全て Windows 実機 (guest/menu.golden) で測った。
//! - LoadMenuA は読むたびに新しいメニューを作り (サブメニューも一つずつ)、最後のエラーを変えない。モジュールが NULL なら実行
//!   ファイル、名前の大文字と小文字は区別しない。無い名前と番号は NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
//! - メニューでないハンドルは ERROR_INVALID_MENU_HANDLE (GetMenuItemCount と GetMenuItemID は -1、GetSubMenu は NULL)。
//!   GetMenuItemID はサブメニューの項目に -1 (エラーは変えない)、範囲の外に -1 と ERROR_INVALID_PARAMETER。GetSubMenu は
//!   サブメニューでない項目と範囲の外 (負も) に NULL (エラーは変えない)。
//! - メニューを渡して作ったウィンドウは、壊すときにメニューとそのサブメニューを壊す。
//! - メニューつきのウィンドウの WM_NCCALCSIZE の既定の処理は、手続きへ WM_UAHINITMENU (lParam は {メニュー, DC, 0x200}、
//!   既定の処理は 1) を一度、最上段の項目ごとに WM_UAHMEASUREMENUITEM (lParam は 23 語の UAHMEASUREMENUITEM、既定の処理が
//!   項目の幅と高さと文字の大きさを書く) を位置の順に送り、項目を左から並べる。項目の幅は文字の幅の和 (メニューの文字の
//!   幅は [`font`]) に [`ITEM_PAD`] を足したもの。行の右から [`WRAP_ROOM`] の内に
//!   収まらない項目は次の行の左へ移る。行の高さは [`ITEM_HEIGHT`]、メニューの行の全体は行の数 × [`ITEM_HEIGHT`] + 1。

pub(crate) mod bar;
pub(crate) mod font;
pub(crate) mod init;
pub(crate) mod system;
pub(crate) mod state;
pub(crate) mod insert;
pub(crate) mod edit;
pub(crate) mod set;
pub(crate) mod rect;
pub(crate) mod resource;
pub(crate) mod target;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

pub use self::bar::Bar;
use self::font::{MenuFont, TEXT_HEIGHT};
pub use self::font::{ITEM_HEIGHT, ITEM_PAD};
use self::resource::load_menu_a;
pub use self::target::Target;
use self::target::{linked, replaced};
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, Rect};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Region;
use crate::win::{Reply, access_violation};

/// メニューの関数。
pub static APIS: [Api; 4] = [
    api!(User32, "LoadMenuA", load_menu_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetMenuItemCount", get_menu_item_count, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetSubMenu", get_sub_menu, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetMenuItemID", get_menu_item_id, crate::win::api::FirstUse::CALLED),
];

/// メニューの行を並べる処理の名前 (WM_NCCALCSIZE と WM_UAHMEASUREMENUITEM の既定の処理)。
pub(super) const LAYOUT: &str = "DefWindowProcA";
/// WM_UAHINITMENU (メニューの行を計り始める)。
pub const WM_UAHINITMENU: u32 = 0x0093;
/// WM_UAHMEASUREMENUITEM (メニューの行の項目を一つ計る)。
pub const WM_UAHMEASUREMENUITEM: u32 = 0x0094;
/// WM_UAHDRAWMENU (メニューの行を描き始める)。
pub const WM_UAHDRAWMENU: u32 = 0x0091;
/// WM_UAHDRAWMENUITEM (メニューの行の項目を一つ描く)。
pub const WM_UAHDRAWMENUITEM: u32 = 0x0092;
/// UAHDRAWMENUITEM の語の数 (DRAWITEMSTRUCT の 12・UAHMENU の 3・UAHMENUITEM の 14)。
const DRAW_ITEM_WORDS: usize = 29;
/// DRAWITEMSTRUCT の itemAction (ODA_DRAWENTIRE)。
const ODA_DRAWENTIRE: u32 = 0x0001;
/// 灰色の項目の ODS_GRAYED・ODS_DISABLED。
const ODS_GRAYED: u32 = 0x0002;
const ODS_DISABLED: u32 = 0x0004;
/// DRAWITEMSTRUCT の itemState: 非活性の色 (ODS_INACTIVE) と、下線を描かない (ODS_NOACCEL)。
const ODS_INACTIVE: u32 = 0x0080;
const ODS_NOACCEL: u32 = 0x0100;
/// メニューの行を描く処理の名前 (WM_NCACTIVATE と WM_NCPAINT の既定の処理)。
const DRAW: &str = "DefWindowProcA";
/// 最初のハンドル (ウィンドウ・アイコン・カーソル・アクセラレータの並びと重ならない奇数)。
const FIRST_MENU: u32 = 0x0007_0001;
/// ハンドルの間隔。
const STEP: u32 = 2;
/// 行の右の端から、項目の右が入ってはいけない幅 (guest/menu.golden の wrap.cx の行と chars の行)。
pub const WRAP_ROOM: i32 = 7;
/// メニューの行の全体の、行の高さの和に足す高さ (guest/menu.golden の上の枠の幅)。
pub(super) const BAR_EXTRA: i32 = 1;
/// UAHMEASUREMENUITEM の語の数。
const MEASURE_WORDS: usize = 23;
/// MEASUREITEMSTRUCT の CtlType (ODT_MENU)。
const ODT_MENU: u32 = 1;

/// メニューの項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// 印 (MF_CHECKED) がついているか。
    pub checked: bool,
    /// 灰色の (選べない、MF_GRAYED) 項目か。Windows 実機 (guest/translateaccel.golden) の TranslateAcceleratorA は、
    /// ポップアップの中の灰色の項目には WM_COMMAND を送らない。
    pub grayed: bool,
    /// 選べない (MF_DISABLED) 項目か。Windows 実機 (guest/menusep.golden) は区切りを灰色で選べない項目にする。
    pub disabled: bool,
    /// 行き先。
    pub target: Target,
    /// 名前 (UTF-16)。
    pub text: Vec<u16>,
    /// メニューの行の項目として計った (WM_UAHMEASUREMENUITEM を送った) か。Windows 実機 (guest/setmenu.golden・
    /// setmenuerr.golden) は、メニューの行を並べ直すとき (SetMenu・DrawMenuBar) WM_UAHINITMENU を送り、計っていない
    /// 項目だけに WM_UAHMEASUREMENUITEM を送る。SetMenuItemInfoA は項目を計っていないことにする (最上段の項目の印を
    /// 変えると、その一つを計り直す)。
    pub measured: bool,
    /// Windows の絵 (HBMMENU_POPUP_*) のついたシステムメニューの項目か。Windows 実機 (guest/sysmenuthick.golden) の
    /// GetMenuState は、SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE の項目に 0x20000000 を足す。
    pub picture: bool,
    /// アプリケーションの項目のデータ (InsertMenuItemA の MIIM_DATA の dwItemData。他の作り方は 0)。
    pub data: u32,
    /// ラジオの印の種類 (MFT_RADIOCHECK) か。GetMenuState は、サブメニューでない項目に 0x200 を足す (Windows 実機 guest/formmenu.golden)。
    pub radio: bool,
}

/// メニュー。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// 項目 (位置の順)。
    pub items: Vec<Item>,
    /// メニューの行としての状態 (UAHMENU の旗)。
    pub bar: Bar,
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

/// 位置で外した項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removed {
    /// 範囲の外で、何も外していない。
    Missing,
    /// 外した項目の行き先。
    Item(Target),
}

/// そのハンドルはメニューでない (メニューを問う操作が拒んだ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotMenu;

/// メニューの集まり。
#[derive(Debug, Default)]
pub struct Menus {
    menus: BTreeMap<u32, Menu>,
    /// ウィンドウのメニューのまま DestroyMenu で壊されたメニュー。ハンドルは無効でも、別のメニューに替えるまで行に残る。
    kept: BTreeMap<u32, Menu>,
    next: u32,
    /// GetSystemMenu をまだ呼んでいないウィンドウがどれも使う、初めのシステムメニュー ([`system::system_bar`])。
    first_system: Option<system::SystemMenu>,
}

/// 次に返すハンドルの控え `next` (0 はまだ返していない) から決まる、新しいハンドルと次の控え。
///
/// # 契約
/// - 拒む: 次の控えが 32 ビットに収まらなければ `None`
/// - 後: 初めは FIRST_MENU、後は控えそのもの。次の控えは返すハンドルより STEP 大きい @kani(menu_handles_never_repeat)
///
/// 篩型で絞らない: 控えはどの値でも (あふれは拒む)
#[flux_rs::spec(fn(u32) -> Option<(u32, u32)>)]
const fn minted(next: u32) -> Option<(u32, u32)> {
    let handle = if next == 0 { FIRST_MENU } else { next };
    match handle.checked_add(STEP) {
        Some(next) => Some((handle, next)),
        None => None,
    }
}

impl Menus {
    /// メニューを新しいハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None` で何も変えない
    /// - 後: FIRST_MENU から STEP ずつの、前に返していないハンドル @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.menus, self.next
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Menu) -> Option<u32>)]
    pub(super) fn insert(&mut self, menu: Menu) -> Option<u32> {
        let (handle, next) = minted(self.next)?;
        self.next = next;
        self.menus.insert(handle, menu);
        Some(handle)
    }

    /// ハンドルのメニュー。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 生きているメニューなら、その項目 @test(sake::guests menu::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Menu>)]
    pub fn get(&self, handle: u32) -> Option<&Menu> {
        self.menus.get(&handle)
    }

    /// メニュー `handle` の位置 `position` の項目の行き先。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 範囲の中の位置の項目の行き先か、範囲の外 (負の位置も) の `None` @test(sake::guests menu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> Result<Option<Target>, NotMenu>)]
    pub fn target(&self, handle: u32, position: u32) -> Result<Option<Target>, NotMenu> {
        let menu = self.menus.get(&handle).ok_or(NotMenu)?;
        Ok(usize::try_from(position.cast_signed()).ok().and_then(|index| menu.items.get(index)).map(|item| item.target))
    }

    /// メニュー `handle` から番号 `id` の項目を探す (MF_BYCOMMAND)。位置の順に見て、サブメニューの項目はその中を先に
    /// 探す (guest/menustate.golden の dup の行: ポップアップの中の項目が、後の最上段の同じ番号の項目より先)。番号のあるサブメニューの項目
    /// そのものは、同じメニューの後の項目に見つからないときの控えで、控えが並べば最後のもの (guest/menuinfo.golden の dup・twice・nest の行)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 見つかれば項目を持つメニューのハンドルと位置、無ければ `None` @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menuinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u16) -> Result<Option<(u32, usize)>, NotMenu>)]
    pub fn find_command(&self, handle: u32, id: u16) -> Result<Option<(u32, usize)>, NotMenu> {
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
            match item.target {
                Target::Command(found) | Target::Separator(found) if found == id => return Ok(Some((at, index))),
                Target::Command(_) | Target::Separator(_) => pending.push((at, next, spare)),
                Target::Popup(sub) => pending.extend([(at, next, spare), (sub, 0, None)]),
                Target::Linked { id: found, sub, .. } => pending.extend([(at, next, if found == id { Some(index) } else { spare }), (sub, 0, None)]),
            }
        }
        Ok(None)
    }

    /// メニュー `from` から (自分とサブメニューを入れ子まで) 辿ってメニュー `to` に着くか。
    ///
    /// # 契約
    /// - 後: `from` が `to` か、`from` の中のサブメニューのどれかから着けば `true` @test(a_menu_reaches_itself_and_its_submenus)
    #[must_use]
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> bool)]
    pub fn reaches(&self, from: u32, to: u32) -> bool {
        let mut pending = vec![from];
        while let Some(at) = pending.pop() {
            if at == to {
                return true;
            }
            pending.extend(self.menus.get(&at).into_iter().flat_map(|menu| &menu.items).filter_map(|item| item.target.submenu()));
        }
        false
    }

    /// メニューの行として計っていない最上段の項目があるか (並べ直すと WM_UAHMEASUREMENUITEM を送る)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 計っていない最上段の項目があれば `Some(true)` @test(sake::guests setmenuerr::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<bool>)]
    pub fn unmeasured(&self, handle: u32) -> Option<bool> {
        Some(self.menus.get(&handle)?.items.iter().any(|item| !item.measured))
    }

    /// ハンドルのメニュー (書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 生きているメニュー @test(sake::guests setmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Menu>)]
    pub fn get_mut(&mut self, handle: u32) -> Option<&mut Menu> {
        self.menus.get_mut(&handle)
    }

    /// メニュー `handle` の位置 `index` の項目 (書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと範囲の外の位置は `None`
    /// - 後: その項目 @test(sake::guests menustate::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize) -> Option<&mut Item>)]
    pub fn item_mut(&mut self, handle: u32, index: usize) -> Option<&mut Item> {
        self.menus.get_mut(&handle)?.items.get_mut(index)
    }

    /// サブメニュー `sub` を `handle` の項目につなぐと輪になるか。輪があると、項目を探す・壊す繰り返しが終わらない。項目をつなぐ操作は全てここを通る。
    ///
    /// # 契約
    /// - 拒む: `sub` が `handle` か、`handle` を (入れ子まで) 中に持てば `Err` @test(a_submenu_never_holds_itself)
    /// - 後: 他は `Ok(())` @test(a_submenu_never_holds_itself)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32, Option<u32>) -> Result<(), User32Case>)]
    fn holds_itself(&self, handle: u32, sub: Option<u32>) -> Result<(), User32Case> {
        match sub {
            Some(sub) if self.reaches(sub, handle) => Err(User32Case::SubmenuInsideItself),
            _ => Ok(()),
        }
    }

    /// メニュー `handle` の位置 `index` (範囲の外なら最後) に項目を差し込む (InsertMenuItemA)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルと、[`Menus::holds_itself`] の輪を作る項目は `Err` で何も変えない @test(a_submenu_never_holds_itself)
    /// - 後: 位置が項目の数より小さければその前に、他は最後に項目を足して `Ok(())` @test(sake::guests insertmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    /// - 失敗: 何も変えない @test(a_submenu_never_holds_itself)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize, Item) -> Result<(), User32Case>)]
    pub fn insert_item(&mut self, handle: u32, index: usize, item: Item) -> Result<(), User32Case> {
        self.holds_itself(handle, item.target.submenu())?;
        let menu = self.menus.get_mut(&handle).ok_or(User32Case::DestroyedMenu)?;
        let at = index.min(menu.items.len());
        menu.items.insert(at, item);
        Ok(())
    }

    /// メニュー `handle` の位置 `index` の項目を `item` に取り替える (ModifyMenuA)。サブメニューの項目を番号の項目に替えようとしてもサブメニューは残り、
    /// 名前と印だけが替わる (Windows 実機 guest/menuedit.golden の modify.plain)。別のサブメニューに替えると前のものを (入れ子まで) 壊す。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドル、範囲の外の位置、[`Menus::holds_itself`] の輪を作る項目は `Err` で何も変えない @test(a_submenu_never_holds_itself)
    /// - 後: その位置の項目は `item` (前がサブメニューで `item` が番号か区切りなら、中身は前のサブメニューのまま)、別のサブメニューに替えたら前のものは無い @test(sake::guests menuedit::the_default_host_matches_windows)
    /// - 変える: self.menus
    /// - 失敗: 何も変えない @test(a_submenu_never_holds_itself)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize, Item) -> Result<(), User32Case>)]
    pub fn replace_item(&mut self, handle: u32, index: usize, item: Item) -> Result<(), User32Case> {
        self.holds_itself(handle, item.target.submenu())?;
        let slot = self.item_mut(handle, index).ok_or(User32Case::DestroyedMenu)?;
        let (target, dropped) = replaced(slot.target, item.target);
        *slot = Item { target, ..item };
        if let Some(sub) = dropped {
            self.destroy(sub);
        }
        Ok(())
    }

    /// メニュー `handle` の位置 `index` の番号の項目を、サブメニュー `sub` (外すなら `None`) につなぐ (SetMenuItemInfoA の MIIM_SUBMENU)。
    /// 別のサブメニューにつなぐか外せば、前のものを (入れ子まで) 壊す (Windows 実機 guest/menuinfo.golden の unlinked.count)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドル、範囲の外の位置、[`linked`] の拒む項目、[`Menus::holds_itself`] の輪を作るサブメニューは `Err` で何も変えない @test(a_submenu_never_holds_itself)
    /// - 後: その項目の行き先は [`linked`] の答え、外れた前のサブメニューは無い @test(sake::guests menuinfo::the_default_host_matches_windows)
    /// - 変える: self.menus
    /// - 失敗: 何も変えない @test(a_submenu_never_holds_itself)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize, Option<u32>) -> Result<(), User32Case>)]
    pub fn link_item(&mut self, handle: u32, index: usize, sub: Option<u32>) -> Result<(), User32Case> {
        self.holds_itself(handle, sub)?;
        let slot = self.item_mut(handle, index).ok_or(User32Case::DestroyedMenu)?;
        let (target, dropped) = linked(slot.target, sub).ok_or(User32Case::LinkUnnumberedItem)?;
        slot.target = target;
        if let Some(sub) = dropped {
            self.destroy(sub);
        }
        Ok(())
    }

    /// メニュー `handle` の、番号 `id` の項目 ([`Menus::find_command`] と同じ順で最初のもの) を消す (DeleteMenu の MF_BYCOMMAND)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: その番号の項目があれば最初のものを消して `Some(true)`、無ければ何も変えずに `Some(false)` @test(the_delphiapp_scenario_translated_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u16) -> Option<bool>)]
    pub fn delete_command(&mut self, handle: u32, id: u16) -> Option<bool> {
        let Some((owner, at)) = self.find_command(handle, id).ok()? else {
            return Some(false);
        };
        self.delete_position(owner, at)
    }

    /// メニュー `handle` の位置 `index` の項目を消す (DeleteMenu の MF_BYPOSITION)。ポップアップの項目なら、そのサブメニューを
    /// (入れ子まで) 壊す (Windows 実機 guest/killmenu.golden の pos.popup7.sub・pos.popup7.nested)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 範囲の内の位置なら項目を消し (サブメニューも壊して) `Some(true)`、範囲の外なら何も変えずに `Some(false)` @test(sake::guests killmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize) -> Option<bool>)]
    pub fn delete_position(&mut self, handle: u32, index: usize) -> Option<bool> {
        match self.remove_position(handle, index)? {
            Removed::Missing => Some(false),
            Removed::Item(target) => {
                if let Some(sub) = target.submenu() {
                    self.destroy(sub);
                }
                Some(true)
            }
        }
    }

    /// メニュー `handle` を項目のサブメニューに持つメニューがあるか。
    ///
    /// # 契約
    /// - 後: どれかの項目の行き先が `handle` のサブメニューなら真 @test(destroying_a_system_menu_or_a_submenu_is_refused)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    pub fn is_submenu(&self, handle: u32) -> bool {
        self.menus.values().any(|menu| menu.items.iter().any(|item| item.target.submenu() == Some(handle)))
    }

    /// メニュー `handle` の位置 `index` の項目を外す (RemoveMenu の MF_BYPOSITION)。サブメニューは壊さない (Windows 実機
    /// guest/formmenu.golden の remove.popup の後の popup)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None`
    /// - 後: 範囲の内の位置なら項目を消し、その行き先、範囲の外なら何も変えずに `Missing` @test(sake::guests formmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize) -> Option<Removed>)]
    pub fn remove_position(&mut self, handle: u32, index: usize) -> Option<Removed> {
        let menu = self.menus.get_mut(&handle)?;
        if index >= menu.items.len() {
            return Some(Removed::Missing);
        }
        Some(Removed::Item(menu.items.remove(index).target))
    }

    /// ウィンドウのメニューの行のメニュー。壊されていても、行に残っていればその項目 (Windows 実機 guest/formbar.golden の
    /// draw.destroyed: GetMenuItemCount は -1 でも、DrawMenuBar の後のクライアントは行の下から始まる)。
    ///
    /// # 契約
    /// - 拒む: メニューでなく、行にも残っていないハンドルは `None`
    /// - 後: 生きているメニューか、行に残っているメニュー @test(sake::guests formbar::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Menu>)]
    pub fn bar(&self, handle: u32) -> Option<&Menu> {
        self.menus.get(&handle).or_else(|| self.kept.get(&handle))
    }

    /// ウィンドウのメニューの行のメニュー ([`Menus::bar`]。書き換える)。
    ///
    /// # 契約
    /// - 拒む: メニューでなく、行にも残っていないハンドルは `None`
    /// - 後: 生きているメニューか、行に残っているメニュー @test(sake::guests formbar::the_default_host_matches_windows)
    /// - 変える: self.menus, self.kept
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Menu>)]
    pub fn bar_mut(&mut self, handle: u32) -> Option<&mut Menu> {
        match self.menus.get_mut(&handle) {
            Some(menu) => Some(menu),
            None => self.kept.get_mut(&handle),
        }
    }

    /// ウィンドウのメニュー `handle` を壊す (DestroyMenu)。サブメニューも (入れ子まで) 壊し、最上段の項目は行に残す。
    ///
    /// # 契約
    /// - 後: `handle` とサブメニューは [`Menus::get`] から消え、最上段の項目は [`Menus::bar`] に残る。メニューでないハンドルは何もしない @test(a_destroyed_bar_keeps_its_row_until_released) @test(sake::guests formbar::the_default_host_matches_windows)
    /// - 変える: self.menus, self.kept
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn destroy_attached(&mut self, handle: u32) {
        let Some(menu) = self.menus.get(&handle).cloned() else { return };
        self.destroy(handle);
        self.kept.insert(handle, menu);
    }

    /// ウィンドウから外れたメニュー `handle` の、行に残っていた項目を忘れる。
    ///
    /// # 契約
    /// - 後: `handle` の残した項目は無い。生きているメニューは変えない @test(a_destroyed_bar_keeps_its_row_until_released)
    /// - 変える: self.kept
    ///
    /// 篩型で絞らない: 番号はどの値でも (表から消すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn release(&mut self, handle: u32) {
        self.kept.remove(&handle);
    }

    /// メニューとそのサブメニューを (入れ子まで) 壊す。
    ///
    /// # 契約
    /// - 後: `handle` と、そこから辿れるサブメニューを全て忘れる。無いハンドルは何もしない @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn destroy(&mut self, handle: u32) {
        let mut pending = vec![handle];
        while let Some(handle) = pending.pop() {
            let Some(menu) = self.menus.remove(&handle) else { continue };
            for item in menu.items {
                pending.extend(item.target.submenu());
            }
        }
    }
}

/// ウィンドウのメニューと、並べた最上段の項目。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowMenu {
    /// メニューのハンドル。
    pub handle: u32,
    /// 最上段の項目の長方形 (ウィンドウの左上からの座標)。まだ並べていないか、位置で消して忘れたなら空。
    pub items: Vec<Rect>,
}


/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: メニューなら項目の数 (最後のエラーは変えない)。他は ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_menu_item_count(ctx: &mut Ctx<'_, '_, User>, (menu,): (u32,)) -> Result<Reply, End> {
    let Some(found) = ctx.dll().menus.get(menu) else {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, u32::MAX);
    };
    Ok(Reply::Return(u32::try_from(found.items.len()).unwrap_or(u32::MAX)))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: その位置の項目がサブメニューならそのハンドル。サブメニューでない項目と範囲の外 (負も) は NULL (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で NULL @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_sub_menu(ctx: &mut Ctx<'_, '_, User>, (menu, position): (u32, u32)) -> Result<Reply, End> {
    match ctx.dll().menus.target(menu, position) {
        Err(NotMenu) => ctx.fail(WinError::INVALID_MENU_HANDLE, 0),
        Ok(found) => Ok(Reply::Return(found.and_then(Target::submenu).unwrap_or(0))),
    }
}

/// # 契約
/// - 拒む: 負の位置、kome の失敗なら `End`
/// - 後: その位置の項目の番号。サブメニューの項目は -1 (最後のエラーは変えない)。範囲の外は ERROR_INVALID_PARAMETER で -1。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_menu_item_id(ctx: &mut Ctx<'_, '_, User>, (menu, position): (u32, u32)) -> Result<Reply, End> {
    if ctx.dll().menus.get(menu).is_some() && position.cast_signed() < 0 {
        return Err(unsupported("GetMenuItemID", User32Case::NegativePosition));
    }
    match ctx.dll().menus.target(menu, position) {
        Err(NotMenu) => ctx.fail(WinError::INVALID_MENU_HANDLE, u32::MAX),
        Ok(Some(Target::Command(id) | Target::Separator(id))) => Ok(Reply::Return(u32::from(id))),
        Ok(Some(Target::Popup(_) | Target::Linked { .. })) => Ok(Reply::Return(u32::MAX)),
        Ok(None) => ctx.fail(WinError::INVALID_PARAMETER, u32::MAX),
    }
}

/// メニュー `handle` の最上段の項目の幅 (文字の幅の和に [`ITEM_PAD`] を足す)。
///
/// # 契約
/// - 拒む: メニューでない、項目が無い、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 位置の順の各項目の (文字の幅の和、項目の幅) @test(sake::guests menu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Result<Vec<(i32, i32)>, End>)]
pub(super) fn widths(ctx: &Ctx<'_, '_, User>, handle: u32) -> Result<Vec<(i32, i32)>, End> {
    let menu = ctx.dll().menus.bar(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    if menu.items.is_empty() {
        return Err(unsupported(LAYOUT, User32Case::MenuWithoutItems));
    }
    let mut out = Vec::with_capacity(menu.items.len());
    let font = MenuFont::of(ctx.core().code_page);
    for item in &menu.items {
        let text = font.text_width(&item.text)?;
        out.push((text, text.saturating_add(ITEM_PAD)));
    }
    Ok(out)
}

/// メニューの行を計るメッセージの lParam。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// WM_UAHINITMENU の UAHMENU。
    Init {
        /// メニュー。
        menu: u32,
        /// 計る DC。
        dc: Hgdi,
        /// メニューの旗 ([`Bar::flags`])。
        flags: u32,
    },
    /// WM_UAHMEASUREMENUITEM の UAHMEASUREMENUITEM。
    Item {
        /// メニュー。
        menu: u32,
        /// 計る DC。
        dc: Hgdi,
        /// 項目の位置。
        position: u32,
        /// 項目の番号かサブメニューのハンドル。
        item: u32,
        /// 文字の幅の和。
        text: i32,
        /// 既定の処理の前の高さ ([`MenuFont::height_before`])。
        height_before: i32,
        /// メニューの旗 ([`Bar::flags`])。
        flags: u32,
    },
}

impl Measure {
    /// 送る中身と、既定の処理が書いた後の中身 (WM_UAHINITMENU は `None`)。
    ///
    /// # 契約
    /// - 後: UAHMENU は {メニュー, DC, 旗}。UAHMEASUREMENUITEM は 23 語 (0: ODT_MENU、2: 項目、4: 書体の前の高さ、6: メニュー、7: DC、8: 旗、9: 位置、他は 0) と、既定の処理の後 (3: 項目の幅、4: ITEM_HEIGHT、12・13: 文字の幅と TEXT_HEIGHT) @test(sake::guests menu::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self) -> (Vec<u8>, Option<Vec<u8>>))]
    pub fn bytes(self) -> (Vec<u8>, Option<Vec<u8>>) {
        let flat = |words: &[u32]| crate::guest::le_bytes(words);
        match self {
            Self::Init { menu, dc, flags } => (flat(&[menu, dc.0, flags]), None),
            Self::Item { menu, dc, position, item, text, height_before, flags } => {
                let mut words = [0u32; MEASURE_WORDS];
                words[0] = ODT_MENU;
                words[2] = item;
                words[4] = height_before.cast_unsigned();
                words[6] = menu;
                words[7] = dc.0;
                words[8] = flags;
                words[9] = position;
                let before = flat(&words);
                measured(&mut words, text);
                (before, Some(flat(&words)))
            }
        }
    }
}

/// UAHMEASUREMENUITEM の語へ既定の処理の答え (文字の幅の和 `text` の項目) を書く。
///
/// # 契約
/// - 後: 3 に項目の幅 (`text` + ITEM_PAD)、4 に ITEM_HEIGHT、12 に `text`、13 に TEXT_HEIGHT @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: words
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u32; _], i32))]
const fn measured(words: &mut [u32; MEASURE_WORDS], text: i32) {
    words[3] = text.saturating_add(ITEM_PAD).cast_unsigned();
    words[4] = ITEM_HEIGHT.cast_unsigned();
    words[12] = text.cast_unsigned();
    words[13] = TEXT_HEIGHT.cast_unsigned();
}

/// WM_UAHMEASUREMENUITEM の既定の処理: lParam の UAHMEASUREMENUITEM のメニュー (6 番の語) の位置 (9 番の語) の項目を計って書く。
///
/// # 契約
/// - 拒む: メニューでない、範囲の外の位置、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 項目の幅と高さと文字の大きさを書き、最後のエラーを 0 にして (Windows 実機 guest/menuicon.golden: 次の
///   WM_UAHMEASUREMENUITEM に入るときに 0) 0。読み書きできなければ access violation @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Reply, End>)]
pub(super) fn measure_item(ctx: &mut Ctx<'_, '_, User>, lparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "DefWindowProcA";
    let mut words = match ctx.read_or_raise::<[u32; MEASURE_WORDS]>(Va::new(lparam))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let menu = ctx.dll().menus.get(words[6]).ok_or(unsupported(API, User32Case::UahMeasureNotMenu))?;
    let item = usize::try_from(words[9]).ok().and_then(|index| menu.items.get(index)).ok_or(unsupported(API, User32Case::UahMeasureOutOfRange))?;
    measured(&mut words, MenuFont::of(ctx.core().code_page).text_width(&item.text)?);
    let bytes: Vec<u8> = crate::guest::le_bytes(&words);
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_fault()? {
        Ok(()) => ctx.fail(WinError::SUCCESS, 0),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// メニューの行を並べ終えたときの WM_NCCALCSIZE の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placing {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 書く長方形の番地 (WM_NCCALCSIZE の lParam)。
    pub lparam: u32,
    /// 渡されたウィンドウの長方形。
    pub rect: Rect,
    /// 計った DC。
    pub dc: Hgdi,
    /// 既定の処理を呼んだスレッドと番地。
    pub(crate) at: At,
}

/// メニューつきのウィンドウの WM_NCCALCSIZE (wParam 0) の既定の処理: 計るメッセージを送り、終われば [`placed`] が行を並べる。
///
/// # 契約
/// - 拒む: [`widths`] の拒むメニュー、灰色の最上段の項目、DC を作れない、列を処理できなければ `End`
/// - 後: 計る DC を作り、WM_UAHINITMENU (今のメニューの旗。答えが 1 でなければ拒む) と、メニューを並べたことにした後の旗で、題名の欄のあるウィンドウなら、まだ計っていない最上段の項目ごとの WM_UAHMEASUREMENUITEM (手続きが既定の処理と違う中身を返せば拒む) を位置の順に送る列を始め、最上段の項目を全て計ったことにする (題名の欄の無いウィンドウは計らない) @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests popmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
/// - 順序: WM_UAHINITMENU → 位置の順の WM_UAHMEASUREMENUITEM → 並べて長方形を書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, Rect) -> Result<Reply, End>)]
pub(super) fn calc_size(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, handle: u32, lparam: u32, rect: Rect) -> Result<Reply, End> {
    let at = ctx.at();
    let widths = widths(ctx, handle)?;
    let height_before = MenuFont::of(ctx.core().code_page).height_before();
    let bounds = seq::window_bounds(ctx, hwnd)?;
    // 題名の欄の無いウィンドウには WM_UAHMEASUREMENUITEM を送らない (Windows 実機 guest/popmenu.golden の plain)。
    let captioned = ctx.dll().window(hwnd.0).is_some_and(|window| window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION);
    let dc = super::needs::window_dc(ctx, hwnd, Region::rect(bounds))?;
    let menu = ctx.dll_mut().menus.bar_mut(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    // 計った後で灰色にした項目は、他と同じに並べる (Windows 実機 guest/formmenu.golden の draw.enabled)。
    if menu.items.iter().any(|item| (item.grayed || item.disabled) && !item.measured || matches!(item.target, Target::Separator(_))) {
        return Err(unsupported(LAYOUT, User32Case::LayOutGrayTopItem));
    }
    let mut steps = vec![Step::Send(Send {
        hwnd,
        message: WM_UAHINITMENU,
        wparam: Param::Value(0),
        lparam: Param::Measure(Measure::Init { menu: handle, dc, flags: menu.bar.flags() }),
        check: Check::MenuInit(hwnd),
    })];
    menu.bar.laid_out = true;
    let flags = menu.bar.flags();
    let measuring = if captioned { menu.items.as_slice() } else { &[] };
    for (position, (item, &(text, _))) in measuring.iter().zip(&widths).enumerate().filter(|(_, (item, _))| !item.measured) {
        let item = match item.target {
            Target::Command(id) | Target::Separator(id) => u32::from(id),
            Target::Popup(sub) | Target::Linked { sub, .. } => sub,
        };
        let position = u32::try_from(position).map_err(|_| unsupported(LAYOUT, User32Case::TooManyItems))?;
        steps.push(Step::Send(Send { hwnd, message: WM_UAHMEASUREMENUITEM, wparam: Param::Value(0), lparam: Param::Measure(Measure::Item { menu: handle, dc, position, item, text, height_before, flags }), check: Check::Nothing }));
    }
    for item in menu.items.iter_mut().filter(|_| captioned) {
        item.measured = true;
    }
    // プロセスで最初に項目を計る前に、最後のエラーを 0 にする (Windows 実機 guest/formmenu.golden の setmenu.one)。
    if steps.len() > 1 && !core::mem::replace(&mut ctx.dll_mut().local.menu_item_measured, true) {
        steps.insert(1, Step::Succeed);
    }
    seq::run(ctx, at.thread, steps, Done::MenuBar(Placing { hwnd, lparam, rect, dc, at }))
}

/// 計るメッセージを送り終えた: DC を消し、項目を並べてウィンドウに覚え、クライアントの長方形を書く。
///
/// # 契約
/// - 拒む: ウィンドウかメニューが無い、[`widths`]・[`layout`] の拒むもの、様式の枠を測っていなければ `End`
/// - 後: 計った DC を消し、行に並べた項目をウィンドウに覚え、渡された長方形を枠とメニューの行だけ縮めて書いて 0。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を消した後で止まる
pub(super) fn placed(ctx: &mut Ctx<'_, '_, User>, placing: Placing) -> Result<Reply, End> {
    super::needs::discard_dc(ctx, placing.dc);
    let width = placing.rect.right.saturating_sub(placing.rect.left);
    let (insets, items, height) = rect::bar_layout(ctx, placing.hwnd, width)?;
    if let Some(menu) = ctx.dll_mut().windows.get_mut(&placing.hwnd).and_then(|window| window.menu.as_mut()) {
        menu.items = items;
    }
    let bar = super::frame::Insets { border: insets.border, top: insets.top.saturating_add(height) };
    super::frame::write_rect(ctx, placing.at, placing.lparam, bar.client(placing.rect), 0)
}

/// 描くウィンドウのメニューの行と、そのメニュー。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、壊したメニューなら `End`
/// - 後: ウィンドウの並べたメニューの行と、そのメニュー @test(sake::guests showframed::the_default_host_matches_windows)
fn drawn_bar<'a>(ctx: &'a Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(&'a WindowMenu, &'a Menu), End> {
    let placed = ctx.dll().window(hwnd.0).and_then(|window| window.menu.as_ref()).ok_or(unsupported(DRAW, User32Case::DrawWithoutMenuBar))?;
    let menu = ctx.dll().menus.get(placed.handle).ok_or(unsupported(DRAW, User32Case::DrawDestroyedMenuBar))?;
    Ok((placed, menu))
}

/// メニューの行を描く段 (Windows 実機 guest/showframed.golden の WM_NCACTIVATE・WM_NCPAINT の既定の処理): 今の旗の
/// WM_UAHINITMENU、メニューを `inactive` (非活性の色) で描いたことにして、新しい旗の WM_UAHINITMENU と WM_UAHDRAWMENU、
/// 最上段の項目ごとの WM_UAHDRAWMENUITEM を位置の順に。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、並べていないメニューの行、印のある最上段の項目、MF_GRAYED と MF_DISABLED の片方だけの最上段の項目、最上段の区切りなら `End`
/// - 後: 上の順の段 @test(sake::guests showframed::the_default_host_matches_windows)
pub(super) fn draw_steps(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, inactive: bool) -> Result<Vec<Step>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    if placed.items.len() != menu.items.len() {
        return Err(unsupported(DRAW, User32Case::DrawUnlaidMenuBar));
    }
    if menu.items.iter().any(|item| item.checked) {
        return Err(unsupported(DRAW, User32Case::DrawTopItemWithMark));
    }
    if menu.items.iter().any(|item| item.grayed != item.disabled || matches!(item.target, Target::Separator(_))) {
        return Err(unsupported(DRAW, User32Case::DrawGrayTopItem));
    }
    let send = |message, lparam, check| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check });
    let mut steps = vec![
        self::init::init_step(hwnd),
        Step::Effect(Effect::BarDrawn { menu: placed.handle, inactive }),
        self::init::init_step(hwnd),
        send(WM_UAHDRAWMENU, Param::MenuDraw(hwnd), Check::Nothing),
    ];
    for position in 0..menu.items.len() {
        let position = u32::try_from(position).map_err(|_| unsupported(DRAW, User32Case::TooManyItems))?;
        steps.push(send(WM_UAHDRAWMENUITEM, Param::MenuItem { hwnd, position }, Check::Nothing));
    }
    Ok(steps)
}

/// WM_UAHDRAWMENU の UAHMENU {メニュー, DC, 旗}。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無ければ `End`
/// - 後: ウィンドウのメニューと `dc` と今の旗の 3 語 @test(sake::guests showframed::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, Hgdi) -> Result<Vec<u8>, End>)]
pub(super) fn draw_menu_bytes(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) -> Result<Vec<u8>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    Ok(crate::guest::le_bytes(&[placed.handle, dc.0, menu.bar.flags()]))
}

/// WM_UAHDRAWMENUITEM の UAHDRAWMENUITEM (29 語。Windows 実機 guest/showframed.golden): DRAWITEMSTRUCT (0: ODT_MENU、
/// 2: 項目の番号かサブメニュー、3: ODA_DRAWENTIRE、4: ODS_NOACCEL と、灰色なら ODS_GRAYED と ODS_DISABLED (guest/formstay.golden の bar.draw.gray)、非活性なら ODS_INACTIVE、5: メニュー、6: DC、7-10: 項目の
/// 長方形 (ウィンドウの左上から)、11: 0)、UAHMENU (12: メニュー、13: DC、14: 旗)、UAHMENUITEM (15: 位置、18: 文字の幅の和、
/// 19: 文字の高さ、他は 0)。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、範囲の外の位置、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 上の 29 語 @test(sake::guests showframed::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32, Hgdi) -> Result<Vec<u8>, End>)]
pub(super) fn draw_item_bytes(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, position: u32, dc: Hgdi) -> Result<Vec<u8>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    let index = usize::try_from(position).map_err(|_| unsupported(DRAW, User32Case::DrawItemOutOfRange))?;
    let (Some(item), Some(rect)) = (menu.items.get(index), placed.items.get(index)) else {
        return Err(unsupported(DRAW, User32Case::DrawItemOutOfRange));
    };
    let mut words = [0u32; DRAW_ITEM_WORDS];
    words[0] = ODT_MENU;
    words[2] = match item.target {
        Target::Command(id) | Target::Separator(id) => u32::from(id),
        Target::Popup(sub) | Target::Linked { sub, .. } => sub,
    };
    words[3] = ODA_DRAWENTIRE;
    let grayed = if item.grayed { ODS_GRAYED | ODS_DISABLED } else { 0 };
    words[4] = ODS_NOACCEL | grayed | if menu.bar.inactive { ODS_INACTIVE } else { 0 };
    words[5] = placed.handle;
    words[6] = dc.0;
    words[7] = rect.left.cast_unsigned();
    words[8] = rect.top.cast_unsigned();
    words[9] = rect.right.cast_unsigned();
    words[10] = rect.bottom.cast_unsigned();
    words[12] = placed.handle;
    words[13] = dc.0;
    words[14] = menu.bar.flags();
    words[15] = position;
    words[18] = MenuFont::of(ctx.core().code_page).text_width(&item.text)?.cast_unsigned();
    words[19] = TEXT_HEIGHT.cast_unsigned();
    Ok(crate::guest::le_bytes(&words))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
