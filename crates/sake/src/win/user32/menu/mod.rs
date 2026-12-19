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
//!   幅は guest/menu.golden の一文字ずつの項目で測った表) に [`ITEM_PAD`] を足したもの。行の右から [`WRAP_ROOM`] の内に
//!   収まらない項目は次の行の左へ移る。行の高さは [`ITEM_HEIGHT`]、メニューの行の全体は行の数 × [`ITEM_HEIGHT`] + 1。

pub(crate) mod system;
pub(crate) mod state;
pub(crate) mod insert;
pub(crate) mod set;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use super::rescursor::{resource_key, table_bytes};
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, Rect};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Region;
use crate::win::{Reply, access_violation};

include!(concat!(env!("OUT_DIR"), "/menu_table.rs"));

/// メニューの関数。
pub static APIS: [Api; 5] = [
    api!(User32, "LoadMenuA", load_menu_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetMenuItemCount", get_menu_item_count, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetSubMenu", get_sub_menu, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetMenuItemID", get_menu_item_id, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetMenuItemRect", get_menu_item_rect),
];

/// メニューの行を並べる処理の名前 (WM_NCCALCSIZE と WM_UAHMEASUREMENUITEM の既定の処理)。
const LAYOUT: &str = "DefWindowProcA";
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
/// DRAWITEMSTRUCT の itemState: 非活性の色 (ODS_INACTIVE) と、下線を描かない (ODS_NOACCEL)。
const ODS_INACTIVE: u32 = 0x0080;
const ODS_NOACCEL: u32 = 0x0100;
/// メニューの行を描く処理の名前 (WM_NCACTIVATE と WM_NCPAINT の既定の処理)。
const DRAW: &str = "DefWindowProcA";
/// WM_UAHINITMENU の既定の処理の答え。
pub const INIT_RESULT: u32 = 1;
/// メニューの資源の種類 (RT_MENU)。
const RT_MENU: u16 = 4;
/// 資源の項目の印: 灰色の (選べない) 項目 (MF_GRAYED)。
const MF_GRAYED: u16 = 0x0001;
/// 資源の項目の印: 印をつけた項目 (MF_CHECKED)。
const MF_CHECKED: u16 = 0x0008;
/// 資源の項目の印: サブメニュー (MF_POPUP)。
const MF_POPUP: u16 = 0x0010;
/// 資源の項目の印: その段の最後の項目 (MF_END)。
const MF_END: u16 = 0x0080;
/// サブメニューの入れ子の最も深い段。
const DEPTH_LIMIT: usize = 8;
/// 最初のハンドル (ウィンドウ・アイコン・カーソル・アクセラレータの並びと重ならない奇数)。
const FIRST_MENU: u32 = 0x0007_0001;
/// ハンドルの間隔。
const STEP: u32 = 2;
/// 行の右の端から、項目の右が入ってはいけない幅 (guest/menu.golden の wrap.cx の行と chars の行)。
pub const WRAP_ROOM: i32 = 7;
/// メニューの行の全体の、行の高さの和に足す高さ (guest/menu.golden の上の枠の幅)。
const BAR_EXTRA: i32 = 1;
/// UAHMEASUREMENUITEM の語の数。
const MEASURE_WORDS: usize = 23;
/// MEASUREITEMSTRUCT の CtlType (ODT_MENU)。
const ODT_MENU: u32 = 1;

/// メニューの項目の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// WM_COMMAND の番号。
    Command(u16),
    /// サブメニューのハンドル。
    Popup(u32),
}

/// メニューの項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// 印 (MF_CHECKED) がついているか。
    pub checked: bool,
    /// 灰色の (選べない、MF_GRAYED) 項目か。Windows 実機 (guest/translateaccel.golden) の TranslateAcceleratorA は、
    /// ポップアップの中の灰色の項目には WM_COMMAND を送らない。
    pub grayed: bool,
    /// 行き先。
    pub target: Target,
    /// 名前 (UTF-16)。
    pub text: Vec<u16>,
    /// メニューの行の項目として計った (WM_UAHMEASUREMENUITEM を送った) か。Windows 実機 (guest/setmenu.golden・
    /// setmenuerr.golden) は、メニューの行を並べ直すとき (SetMenu・DrawMenuBar) WM_UAHINITMENU を送り、計っていない
    /// 項目だけに WM_UAHMEASUREMENUITEM を送る。SetMenuItemInfoA は項目を計っていないことにする (最上段の項目の印を
    /// 変えると、その一つを計り直す)。
    pub measured: bool,
}

/// メニュー。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// 項目 (位置の順)。
    pub items: Vec<Item>,
    /// メニューの行としての状態 (UAHMENU の旗)。
    pub bar: Bar,
}

/// メニューの行としての状態。Windows 実機 (guest/menu.golden・menuicon.golden・showframed.golden) の UAHMENU の旗は、
/// いつも [`BAR_BASE`]、一度並べた後は [`BAR_LAID_OUT`] も、非活性の色で描いた後は [`BAR_INACTIVE`] も立つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bar {
    /// メニューの行として一度並べたか (WM_UAHINITMENU の後、WM_UAHMEASUREMENUITEM の前に立つ)。
    pub laid_out: bool,
    /// 最後に非活性の色で描いたか。
    pub inactive: bool,
}

/// UAHMENU の旗のいつも立つ印。
const BAR_BASE: u32 = 0x0200;
/// UAHMENU の旗の、一度並べた印。
const BAR_LAID_OUT: u32 = 0x0800;
/// UAHMENU の旗の、非活性の色で描いた印。
const BAR_INACTIVE: u32 = 0x0010;

impl Bar {
    /// UAHMENU の旗。
    ///
    /// # 契約
    /// - 後: [`BAR_BASE`] に、並べていれば [`BAR_LAID_OUT`]、非活性で描いていれば [`BAR_INACTIVE`] を足したもの @test(sake::guests menuicon::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn flags(self) -> u32 {
        BAR_BASE | if self.laid_out { BAR_LAID_OUT } else { 0 } | if self.inactive { BAR_INACTIVE } else { 0 }
    }
}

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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Menu) -> Option<u32>)]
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
    /// 探す (guest/menustate.golden の dup の行: ポップアップの中の項目が、後の最上段の同じ番号の項目より先)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 見つかれば項目を持つメニューのハンドルと位置、無ければ `None` @test(sake::guests menustate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u16) -> Result<Option<(u32, usize)>, NotMenu>)]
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

    /// メニュー `handle` の位置 `index` (範囲の外なら最後) に項目を差し込む (InsertMenuItemA)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `None` で何も変えない
    /// - 後: 位置が項目の数より小さければその前に、他は最後に項目を足して `Some(())` @test(sake::guests insertmenu::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize, Item) -> Option<()>)]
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u16) -> Option<bool>)]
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, usize) -> Option<bool>)]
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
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

/// ウィンドウのメニューと、並べた最上段の項目。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowMenu {
    /// メニューのハンドル。
    pub handle: u32,
    /// 最上段の項目の長方形 (ウィンドウの左上からの座標)。まだ並べていなければ空。
    pub items: Vec<Rect>,
}

/// 資源を読む位置。
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// 16 ビットを一つ読む。
    ///
    /// # 契約
    /// - 拒む: 資源の終わりを越えれば `End`
    /// - 後: 次の 16 ビット (little endian) @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u16, End>)]
    fn word(&mut self) -> Result<u16, End> {
        let end = self.at.checked_add(2).ok_or(broken())?;
        let [low, high] = *self.bytes.get(self.at..end).and_then(|pair| <&[u8; 2]>::try_from(pair).ok()).ok_or(broken())?;
        self.at = end;
        Ok(u16::from_le_bytes([low, high]))
    }

    /// 0 で終わる UTF-16 の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 の前に資源が尽きれば `End`
    /// - 後: 終わりの 0 を除いた名前 @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 名前の途中で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<u16>, End>)]
    fn text(&mut self) -> Result<Vec<u16>, End> {
        let mut text = Vec::new();
        loop {
            match self.word()? {
                0 => return Ok(text),
                unit => text.push(unit),
            }
        }
    }
}

/// 壊れた資源。
///
/// # 契約
/// - 後: LoadMenuA の壊れたメニューの資源の `End` @test(sake::guests menu::the_default_host_matches_windows)
fn broken() -> End {
    unsupported("LoadMenuA", User32Case::BrokenMenuResource)
}

/// 資源の一つの段 (と入れ子のサブメニュー) を読み、メニューを作る。
///
/// # 契約
/// - 拒む: 壊れた資源、測っていない項目の印 (MF_GRAYED・MF_CHECKED・MF_POPUP・MF_END の他)、名前の空の項目 (区切り)、項目の無い段、[`DEPTH_LIMIT`] より深い入れ子、ハンドルが尽きれば `End`
/// - 後: 段の項目 (サブメニューは先に作ったハンドル) のメニューのハンドル @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: menus, reader.at
/// - 失敗: 変えうる menus, reader.at — 入れ子のサブメニューを作った後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Reader, &mut Menus, usize) -> Result<u32, End>)]
fn parse(reader: &mut Reader<'_>, menus: &mut Menus, depth: usize) -> Result<u32, End> {
    const API: &str = "LoadMenuA";
    if depth > DEPTH_LIMIT {
        return Err(unsupported(API, User32Case::SubmenusTooDeep));
    }
    let mut menu = Menu::default();
    loop {
        let flags = reader.word()?;
        if flags & !(MF_GRAYED | MF_CHECKED | MF_POPUP | MF_END) != 0 {
            return Err(unsupported(API, User32Case::UnmeasuredItemMark));
        }
        let id = if flags & MF_POPUP == 0 { Some(reader.word()?) } else { None };
        let text = reader.text()?;
        if text.is_empty() {
            return Err(unsupported(API, User32Case::EmptyNameItem));
        }
        let target = match id {
            Some(id) => Target::Command(id),
            None => Target::Popup(parse(reader, menus, depth.saturating_add(1))?),
        };
        menu.items.push(Item { checked: flags & MF_CHECKED != 0, grayed: flags & MF_GRAYED != 0, target, text, measured: false });
        if flags & MF_END != 0 {
            break;
        }
    }
    menus.insert(menu).ok_or(unsupported(API, User32Case::MenuHandlesExhausted))
}

/// 資源のメニューを読む。
///
/// # 契約
/// - 拒む: [`resource_key`]・[`table_bytes`]・[`parse`] の拒むもの、拡張の形 (版か見出しの大きさが 0 でない) の資源なら `End`
/// - 後: モジュールが NULL なら実行ファイル。在るメニューは新しいメニュー (サブメニューも新しく作る) のハンドルを返し、最後のエラーは変えない。無いメニューは NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と内容を読むか、サブメニューを作るか、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn load_menu_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadMenuA";
    let (module, key) = match resource_key(ctx, API, args)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let (_, core, env) = ctx.parts();
    let Some(bytes) = table_bytes(core, env, API, module, RT_MENU, &key)? else {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
    };
    let mut reader = Reader { bytes: &bytes, at: 0 };
    if reader.word()? != 0 || reader.word()? != 0 {
        return Err(unsupported(API, User32Case::ExtendedMenuResource));
    }
    let handle = parse(&mut reader, &mut ctx.dll_mut().menus, 0)?;
    Ok(Reply::Return(handle))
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
        Ok(Some(Target::Popup(sub))) => Ok(Reply::Return(sub)),
        Ok(Some(Target::Command(_)) | None) => Ok(Reply::Return(0)),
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
        Ok(Some(Target::Command(id))) => Ok(Reply::Return(u32::from(id))),
        Ok(Some(Target::Popup(_))) => Ok(Reply::Return(u32::MAX)),
        Ok(None) => ctx.fail(WinError::INVALID_PARAMETER, u32::MAX),
    }
}

/// # 契約
/// - 拒む: 無いウィンドウ、ウィンドウのメニューでないメニュー、まだ並べていないメニューの行、範囲の外の項目なら `End`
/// - 後: 最上段の項目の長方形 (画面の座標) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_menu_item_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, menu, item, rect): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    const API: &str = "GetMenuItemRect";
    let Some(window) = ctx.dll().window(hwnd) else {
        return Err(unsupported(API, User32Case::MissingWindow));
    };
    let Some(placed) = window.menu.as_ref().filter(|placed| placed.handle == menu) else {
        return Err(unsupported(API, User32Case::NotWindowMenuBar));
    };
    if placed.items.is_empty() {
        return Err(unsupported(API, User32Case::MenuBarNotLaidOut));
    }
    let Some(found) = usize::try_from(item).ok().and_then(|index| placed.items.get(index)) else {
        return Err(unsupported(API, User32Case::ItemOutOfRange));
    };
    let (left, top) = (window.window.left, window.window.top);
    let screen = Rect { left: found.left.saturating_add(left), top: found.top.saturating_add(top), right: found.right.saturating_add(left), bottom: found.bottom.saturating_add(top) };
    let at = ctx.at();
    super::frame::write_rect(ctx, at, rect, screen, 1)
}

/// 名前の文字の幅の和 (メニューの文字の幅の表から)。
///
/// # 契約
/// - 拒む: 表に無い文字 (幅を測っていない文字) があれば `End`
/// - 後: 文字ごとの幅の和 @test(sake::guests menu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16]) -> Result<i32, End>)]
pub fn text_width(text: &[u16]) -> Result<i32, End> {
    let mut width: i32 = 0;
    for unit in text {
        let Ok(found) = MENU_CHARS.binary_search_by_key(unit, |&(code, _)| code) else {
            return Err(unsupported(LAYOUT, User32Case::UnmeasuredCharWidth));
        };
        let (_, advance) = MENU_CHARS.get(found).copied().ok_or(unsupported(LAYOUT, User32Case::UnmeasuredCharWidth))?;
        width = width.saturating_add(i32::from(advance));
    }
    Ok(width)
}

/// メニュー `handle` の最上段の項目の幅 (文字の幅の和に [`ITEM_PAD`] を足す)。
///
/// # 契約
/// - 拒む: メニューでない、項目が無い、[`text_width`] の拒む名前なら `End`
/// - 後: 位置の順の各項目の (文字の幅の和、項目の幅) @test(sake::guests menu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Result<Vec<(i32, i32)>, End>)]
fn widths(ctx: &Ctx<'_, '_, User>, handle: u32) -> Result<Vec<(i32, i32)>, End> {
    let menu = ctx.dll().menus.get(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    if menu.items.is_empty() {
        return Err(unsupported(LAYOUT, User32Case::MenuWithoutItems));
    }
    let mut out = Vec::with_capacity(menu.items.len());
    for item in &menu.items {
        let text = text_width(&item.text)?;
        out.push((text, text.saturating_add(ITEM_PAD)));
    }
    Ok(out)
}

/// 項目を左から並べる。`left`・`right` は行の左右の端、`top` は最初の行の上 (ウィンドウの左上からの座標)。
///
/// # 契約
/// - 拒む: 行の初めの項目が一つで行に収まらなければ `End`
/// - 後: 各項目の長方形と、メニューの行の全体の高さ (行の数 × ITEM_HEIGHT + 1)。項目は右が `right - WRAP_ROOM` を越えれば次の行の左へ移る @test(sake::guests menu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[i32], i32, i32, i32) -> Result<(Vec<Rect>, i32), End>)]
pub fn layout(widths: &[i32], left: i32, top: i32, right: i32) -> Result<(Vec<Rect>, i32), End> {
    let limit = right.saturating_sub(WRAP_ROOM);
    let mut rects = Vec::with_capacity(widths.len());
    let (mut x, mut y, mut lines) = (left, top, 1i32);
    for &width in widths {
        if x != left && x.saturating_add(width) > limit {
            x = left;
            y = y.saturating_add(ITEM_HEIGHT);
            lines = lines.saturating_add(1);
        }
        if x.saturating_add(width) > limit {
            return Err(unsupported(LAYOUT, User32Case::ItemOverflowsRow));
        }
        rects.push(Rect { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(ITEM_HEIGHT) });
        x = x.saturating_add(width);
    }
    Ok((rects, lines.saturating_mul(ITEM_HEIGHT).saturating_add(BAR_EXTRA)))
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
        /// メニューの旗 ([`Bar::flags`])。
        flags: u32,
    },
}

impl Measure {
    /// 送る中身と、既定の処理が書いた後の中身 (WM_UAHINITMENU は `None`)。
    ///
    /// # 契約
    /// - 後: UAHMENU は {メニュー, DC, 旗}。UAHMEASUREMENUITEM は 23 語 (0: ODT_MENU、2: 項目、4: 高さ 16、6: メニュー、7: DC、8: 旗、9: 位置、他は 0) と、既定の処理の後 (3: 項目の幅、4: ITEM_HEIGHT、12・13: 文字の幅と TEXT_HEIGHT) @test(sake::guests menu::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self) -> (Vec<u8>, Option<Vec<u8>>))]
    pub fn bytes(self) -> (Vec<u8>, Option<Vec<u8>>) {
        let flat = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
        match self {
            Self::Init { menu, dc, flags } => (flat(&[menu, dc.0, flags]), None),
            Self::Item { menu, dc, position, item, text, flags } => {
                let mut words = [0u32; MEASURE_WORDS];
                words[0] = ODT_MENU;
                words[2] = item;
                words[4] = HEIGHT_BEFORE.cast_unsigned();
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
/// - 拒む: メニューでない、範囲の外の位置、[`text_width`] の拒む名前なら `End`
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
    let mut words = match abi::read_value::<[u32; MEASURE_WORDS]>(ctx.core().process, ctx.env(), Va::new(lparam)).or_fault()? {
        Ok(words) => words,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let menu = ctx.dll().menus.get(words[6]).ok_or(unsupported(API, User32Case::UahMeasureNotMenu))?;
    let item = usize::try_from(words[9]).ok().and_then(|index| menu.items.get(index)).ok_or(unsupported(API, User32Case::UahMeasureOutOfRange))?;
    measured(&mut words, text_width(&item.text)?);
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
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
/// - 後: 計る DC を作り、WM_UAHINITMENU (今のメニューの旗。答えが 1 でなければ拒む) と、メニューを並べたことにした後の旗で、まだ計っていない最上段の項目ごとの WM_UAHMEASUREMENUITEM (手続きが既定の処理と違う中身を返せば拒む) を位置の順に送る列を始め、最上段の項目を全て計ったことにする @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
/// - 順序: WM_UAHINITMENU → 位置の順の WM_UAHMEASUREMENUITEM → 並べて長方形を書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, Rect) -> Result<Reply, End>)]
pub(super) fn calc_size(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, handle: u32, lparam: u32, rect: Rect) -> Result<Reply, End> {
    let at = ctx.at();
    let widths = widths(ctx, handle)?;
    let bounds = seq::window_bounds(ctx, hwnd)?;
    let dc = super::needs::window_dc(ctx, hwnd, Region::rect(bounds))?;
    let menu = ctx.dll_mut().menus.get_mut(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    if menu.items.iter().any(|item| item.grayed) {
        return Err(unsupported(LAYOUT, User32Case::LayOutGrayTopItem));
    }
    let mut steps = vec![Step::Send(Send {
        hwnd,
        message: WM_UAHINITMENU,
        wparam: Param::Value(0),
        lparam: Param::Measure(Measure::Init { menu: handle, dc, flags: menu.bar.flags() }),
        check: Check::Equals(INIT_RESULT),
    })];
    menu.bar.laid_out = true;
    let flags = menu.bar.flags();
    for (position, (item, &(text, _))) in menu.items.iter().zip(&widths).enumerate().filter(|(_, (item, _))| !item.measured) {
        let item = match item.target {
            Target::Command(id) => u32::from(id),
            Target::Popup(sub) => sub,
        };
        let position = u32::try_from(position).map_err(|_| unsupported(LAYOUT, User32Case::TooManyItems))?;
        steps.push(Step::Send(Send { hwnd, message: WM_UAHMEASUREMENUITEM, wparam: Param::Value(0), lparam: Param::Measure(Measure::Item { menu: handle, dc, position, item, text, flags }), check: Check::Nothing }));
    }
    for item in &mut menu.items {
        item.measured = true;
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
    let window = ctx.dll().window(placing.hwnd.0).ok_or(unsupported(LAYOUT, User32Case::DestroyedWhileMeasuring))?;
    let handle = window.menu.as_ref().map(|menu| menu.handle).ok_or(unsupported(LAYOUT, User32Case::RemovedWhileMeasuring))?;
    let insets = super::frame::window_insets("DefWindowProcA", window)?;
    let width = placing.rect.right.saturating_sub(placing.rect.left);
    let item_widths: Vec<i32> = widths(ctx, handle)?.into_iter().map(|(_, item)| item).collect();
    let (items, height) = layout(&item_widths, insets.border, insets.top, width.saturating_sub(insets.border))?;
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
/// - 拒む: ウィンドウかメニューの行が無い、並べていないメニューの行、印のある最上段の項目、灰色の最上段の項目なら `End`
/// - 後: 上の順の段 @test(sake::guests showframed::the_default_host_matches_windows)
pub(super) fn draw_steps(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, inactive: bool) -> Result<Vec<Step>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    if placed.items.len() != menu.items.len() {
        return Err(unsupported(DRAW, User32Case::DrawUnlaidMenuBar));
    }
    if menu.items.iter().any(|item| item.checked) {
        return Err(unsupported(DRAW, User32Case::DrawTopItemWithMark));
    }
    if menu.items.iter().any(|item| item.grayed) {
        return Err(unsupported(DRAW, User32Case::DrawGrayTopItem));
    }
    let send = |message, lparam, check| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check });
    let mut steps = vec![
        send(WM_UAHINITMENU, Param::MenuInit(hwnd), Check::Equals(INIT_RESULT)),
        Step::Effect(Effect::BarDrawn { menu: placed.handle, inactive }),
        send(WM_UAHINITMENU, Param::MenuInit(hwnd), Check::Equals(INIT_RESULT)),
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
    Ok([placed.handle, dc.0, menu.bar.flags()].iter().flat_map(|word| word.to_le_bytes()).collect())
}

/// WM_UAHDRAWMENUITEM の UAHDRAWMENUITEM (29 語。Windows 実機 guest/showframed.golden): DRAWITEMSTRUCT (0: ODT_MENU、
/// 2: 項目の番号かサブメニュー、3: ODA_DRAWENTIRE、4: ODS_NOACCEL と非活性なら ODS_INACTIVE、5: メニュー、6: DC、7-10: 項目の
/// 長方形 (ウィンドウの左上から)、11: 0)、UAHMENU (12: メニュー、13: DC、14: 旗)、UAHMENUITEM (15: 位置、18: 文字の幅の和、
/// 19: 文字の高さ、他は 0)。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、範囲の外の位置、[`text_width`] の拒む名前なら `End`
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
        Target::Command(id) => u32::from(id),
        Target::Popup(sub) => sub,
    };
    words[3] = ODA_DRAWENTIRE;
    words[4] = ODS_NOACCEL | if menu.bar.inactive { ODS_INACTIVE } else { 0 };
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
    words[18] = text_width(&item.text)?.cast_unsigned();
    words[19] = TEXT_HEIGHT.cast_unsigned();
    Ok(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

#[cfg(test)]
mod tests;
