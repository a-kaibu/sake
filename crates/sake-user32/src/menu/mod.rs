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
//!   幅は [`font`]) に [`ITEM_PAD`] を足したもの。行の右から [`sake_user32_core::menubar::WRAP_ROOM`] の内に
//!   収まらない項目は次の行の左へ移る。行の高さは [`ITEM_HEIGHT`]、メニューの行の全体は行の数 × [`ITEM_HEIGHT`] + 1。

pub(crate) mod font;
pub(crate) mod init;
pub(crate) mod measure;
pub(crate) mod items;
pub(crate) mod system;
pub(crate) mod set;
pub(crate) mod rect;
pub(crate) mod resource;
pub(crate) mod tracking;

use sake_num::{Absent, OrAbsent};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;

pub use sake_user32_core::menu::{Menu, Menus};
use sake_user32_core::menu::calls::{self, Menuing};
use crate::frame::FirstUse;
pub(crate) use sake_user32_core::menu::item;
use self::font::{MenuFont, TEXT_HEIGHT};
pub use self::font::{ITEM_HEIGHT, ITEM_PAD};
use self::item::{MFS_DISABLED, MFS_GRAYED, UNLAID_KINDS};
use super::seq::{Check, Effect, Param, Send, Step};
use super::Hwnd;
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake_gdi32::Hgdi;

/// メニューの行を並べる処理の名前 (WM_NCCALCSIZE と WM_UAHMEASUREMENUITEM の既定の処理)。
pub(super) const LAYOUT: &str = "DefWindowProcA";
/// WM_UAHINITMENU (メニューの行を計り始める)。
pub use sake_user32_core::wm::WM_UAHINITMENU;
/// WM_UAHMEASUREMENUITEM (メニューの行の項目を一つ計る)。
pub use sake_user32_core::wm::WM_UAHMEASUREMENUITEM;
/// WM_UAHDRAWMENU (メニューの行を描き始める)。
pub use sake_user32_core::wm::WM_UAHDRAWMENU;
/// WM_UAHDRAWMENUITEM (メニューの行の項目を一つ描く)。
pub use sake_user32_core::wm::WM_UAHDRAWMENUITEM;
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
/// 灰色で選べない項目の状態。
const GRAY: u32 = MFS_GRAYED | MFS_DISABLED;
/// MEASUREITEMSTRUCT の CtlType (ODT_MENU)。
const ODT_MENU: u32 = 1;

pub use sake_user32_core::windowmenu::WindowMenu;
pub use self::measure::Placing;
pub(super) use self::measure::{calc_size, measure_item, measure_message, placed};

impl User {
    /// ウィンドウ `hwnd` のメニューの行をメニュー `menu` にし (0 なら外し)、前の行のメニューを手放す。
    ///
    /// # 契約
    /// - 後: 行が `menu` になり、前の行のメニューがあれば手放す @test(sake::guests setmenu::the_default_host_matches_windows)
    pub(crate) fn give_bar(&mut self, hwnd: Hwnd, menu: u32) {
        if let Some(before) = self.bars.put(hwnd, (menu != 0).then_some(menu)) {
            self.menus.release(before);
        }
    }
}

/// 描くウィンドウのメニューの行と、そのメニュー。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、壊したメニューなら `End`
/// - 後: ウィンドウの並べたメニューの行と、そのメニュー @test(sake::guests showframed::the_default_host_matches_windows)
fn drawn_bar<'a>(ctx: &'a Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(&'a WindowMenu, &'a Menu), End> {
    let placed = ctx.dll().bars.of(hwnd).ok_or(unsupported(DRAW, User32Case::DrawWithoutMenuBar))?;
    let menu = ctx.dll().menus.get(placed.handle).ok_or(unsupported(DRAW, User32Case::DrawDestroyedMenuBar))?;
    Ok((placed, menu))
}

/// メニューの行を描く段 (Windows 実機 guest/showframed.golden の WM_NCACTIVATE・WM_NCPAINT の既定の処理): 今の旗の
/// WM_UAHINITMENU、メニューを `inactive` (非活性の色) で描いたことにして、新しい旗の WM_UAHINITMENU と WM_UAHDRAWMENU、
/// 最上段の項目ごとの WM_UAHDRAWMENUITEM を位置の順に。古くなった行 ([`Menu::stale`]) は、初めの WM_UAHINITMENU に続けて
/// まだ計っていない項目を計り、クライアントを変えずに並べ直してから描く (Windows 実機 guest/menulazy.golden)。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、MF_GRAYED と MF_DISABLED の他の状態のある最上段の項目、丸の印と右寄せの他の種類かビットマップの最上段の項目、並べ直せない行なら `End`
/// - 後: 上の順の段 @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests menulazy::the_default_host_matches_windows)
pub(super) fn draw_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, inactive: bool) -> Result<Vec<Step>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    if menu.items.iter().any(|item| item.kind.has(UNLAID_KINDS) || item.bitmap != 0) {
        return Err(unsupported(DRAW, User32Case::LayOutTopItemKind));
    }
    if menu.items.iter().any(|item| item.state.bits() & !GRAY != 0) {
        return Err(unsupported(DRAW, User32Case::DrawTopItemWithMark));
    }
    let (handle, count) = (placed.handle, menu.items.len());
    let stale = menu.stale(placed.items.len(), measure::captioned_window(ctx, hwnd));
    let mut steps = if stale {
        let steps = measure::measuring(ctx, hwnd, handle, measure::Flagging::Frame)?;
        rect::lay(ctx, hwnd)?;
        steps
    } else {
        vec![self::init::init_step(hwnd)]
    };
    let send = |message, lparam, check| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check });
    steps.extend([
        Step::Effect(Effect::BarDrawn { menu: handle, inactive }),
        self::init::init_step(hwnd),
        send(WM_UAHDRAWMENU, Param::MenuDraw(hwnd), Check::Nothing),
    ]);
    for position in 0..count {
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
pub(super) fn draw_menu_bytes(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) -> Result<Vec<u8>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    Ok(sake::guest::le_bytes(&[placed.handle, dc.0, menu.bar.flags()]))
}

/// WM_UAHDRAWMENUITEM の UAHDRAWMENUITEM (29 語。Windows 実機 guest/showframed.golden): DRAWITEMSTRUCT (0: ODT_MENU、
/// 2: 項目の番号かサブメニュー、3: ODA_DRAWENTIRE、4: ODS_NOACCEL と、MF_GRAYED なら ODS_GRAYED と ODS_DISABLED、MF_DISABLED だけなら ODS_DISABLED (guest/menugray.golden)、非活性なら ODS_INACTIVE、5: メニュー、6: DC、7-10: 項目の
/// 長方形 (ウィンドウの左上から)、11: 0)、UAHMENU (12: メニュー、13: DC、14: 旗)、UAHMENUITEM (15: 位置、18: 文字の幅の和、
/// 19: 文字の高さ、他は 0)。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、範囲の外の位置、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 上の 29 語 @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests menugray::the_default_host_matches_windows)
pub(super) fn draw_item_bytes(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, position: u32, dc: Hgdi) -> Result<Vec<u8>, End> {
    let (placed, menu) = drawn_bar(ctx, hwnd)?;
    let index = usize::try_from(position).map_err(|_| unsupported(DRAW, User32Case::DrawItemOutOfRange))?;
    let (Some(item), Some(rect)) = (menu.items.get(index), placed.items.get(index)) else {
        return Err(unsupported(DRAW, User32Case::DrawItemOutOfRange));
    };
    let mut words = [0u32; DRAW_ITEM_WORDS];
    words[0] = ODT_MENU;
    words[2] = item.sub.absent(Absent::Unset, item.id);
    words[3] = ODA_DRAWENTIRE;
    let grayed = if item.state.has(MFS_GRAYED) { ODS_GRAYED } else { 0 };
    let disabled = if item.state.has(MFS_GRAYED | MFS_DISABLED) { ODS_DISABLED } else { 0 };
    words[4] = ODS_NOACCEL | grayed | disabled | if menu.bar.inactive { ODS_INACTIVE } else { 0 };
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
    words[18] = MenuFont::of(ctx.core().code_page).text_width(item.name())?.cast_unsigned();
    words[19] = TEXT_HEIGHT.cast_unsigned();
    Ok(sake::guest::le_bytes(&words))
}

#[cfg(kani)]
mod proofs;

/// メニューの表だけを見る関数の借りる状態。
pub(crate) fn menuing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Menuing<'a> {
    let user = ctx.dll_mut();
    Menuing { menus: &mut user.menus, bars: &user.bars }
}

/// メニューの表だけを見る関数の表。
pub static APIS: [Api; 15] = [
    row!(User32, "GetMenuItemCount", pure(menuing) calls::get_menu_item_count, FirstUse::CALLED),
    row!(User32, "GetSubMenu", pure(menuing) calls::get_sub_menu, FirstUse::CALLED),
    row!(User32, "GetMenuItemID", pure(menuing) calls::get_menu_item_id, FirstUse::CALLED),
    row!(User32, "GetMenuState", pure(menuing) calls::get_menu_state, FirstUse::CALLED),
    row!(User32, "CheckMenuItem", pure(menuing) calls::check_menu_item),
    row!(User32, "EnableMenuItem", pure(menuing) calls::enable_menu_item),
    row!(User32, "CheckMenuRadioItem", pure(menuing) calls::check_menu_radio_item, FirstUse::CALLED),
    row!(User32, "GetMenuCheckMarkDimensions", pure(menuing) calls::get_menu_check_mark_dimensions, FirstUse::CALLED),
    row!(User32, "IsMenu", pure(menuing) calls::is_menu, FirstUse::CALLED),
    row!(User32, "SetMenuItemBitmaps", pure(menuing) calls::set_menu_item_bitmaps, FirstUse::CALLED),
    row!(User32, "SetMenuDefaultItem", pure(menuing) calls::set_menu_default_item),
    row!(User32, "GetMenuDefaultItem", pure(menuing) calls::get_menu_default_item),
    row!(User32, "CreateMenu", pure(menuing) calls::create_menu, FirstUse::CALLED),
    row!(User32, "CreatePopupMenu", pure(menuing) calls::create_menu, FirstUse::CALLED),
    row!(User32, "DestroyMenu", pure(menuing) calls::destroy_menu),
];
