//! メニューの行の項目を並べることと GetMenuItemRect。
//!
//! Windows 実機 (guest/menu.golden・killmenu.golden) で測った規則:
//! - 項目は左から並べ、行の右から [`WRAP_ROOM`] の内に収まらない項目は次の行の左へ移る。行の高さは [`ITEM_HEIGHT`]。
//! - GetMenuItemRect は最上段の項目の長方形を画面の座標で書いて TRUE、最後のエラーは変えない。
//! - 位置で消したメニューを付けたウィンドウは並べた長方形を忘れ、次の GetMenuItemRect が手続きへ WM_UAHINITMENU を一度
//!   送ってから並べ直す (UAHMENU の旗は並べた印 0x800 だけ。WM_UAHMEASUREMENUITEM は送らない。並べ直した長方形は、続く DrawMenuBar の後と同じ)。

use sake_save::Save;
use sake_geom::Point;
use sake::win::state;
use sake::guest::Va;
use sake::win::args::{Hmenu, MenuItem};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use super::super::frame::Insets;
use super::super::{Hwnd, Rect};
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::item::MFT_RIGHTJUSTIFY;
use super::{ITEM_HEIGHT, LAYOUT, Measure, WM_UAHINITMENU, widths};
use sake_user32_core::menubar::{Row, Strip, justify, layout, on_screen};
use sake::end::End;
use sake::win::api::{Api, At, unsupported};
use sake_gdi32::Hgdi;
use sake::win::Reply;

/// メニューの行の長方形の関数。
pub static APIS: [Api; 1] = [
    row!(User32, "GetMenuItemRect", get_menu_item_rect),
];

/// # 契約
/// - 拒む: 無いウィンドウ、ウィンドウのメニューでないメニュー、[`super::Menu::relaid_flags`] の拒む、並べた長方形を忘れた行、[`bar_layout`] の拒む行、DC を作れない、列を処理できない、範囲の外の項目なら `End`
/// - 後: 並べた長方形を忘れた行 (位置で消した後。Windows 実機 guest/killmenu.golden) は計る DC を作り、WM_UAHINITMENU (旗は [`super::Menu::relaid_flags`]。答えが 1 でなければ拒む) を送る列を始め、終われば [`relaid`] が並べ直して答える。並べた行は最上段の項目の長方形 (画面の座標) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hmenu, MenuItem, Va)) -> Result<Reply, End>)]
fn get_menu_item_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, menu, item, rect): (Hwnd, Hmenu, MenuItem, Va)) -> Result<Reply, End> {
    const API: &str = "GetMenuItemRect";
    let at = ctx.at();
    // ウィンドウを指さなければ、開いているポップアップの項目を答える (guest/menubar.golden)。
    if hwnd.0 == 0 {
        return popup_item_rect(ctx, menu, item.0, rect);
    }
    let Some(window) = ctx.dll().window(hwnd.0) else {
        return Err(unsupported(API, User32Case::MissingWindow));
    };
    let Some(placed) = window.menu.as_ref().filter(|placed| placed.handle == menu.0) else {
        return Err(unsupported(API, User32Case::NotWindowMenuBar));
    };
    if !placed.items.is_empty() {
        return item_rect(ctx, Relaying { hwnd, item: item.0, rect: rect.get(), dc: None, at });
    }
    let Some(flags) = ctx.dll().menus.bar(menu.0).and_then(super::Menu::relaid_flags) else {
        return Err(unsupported(API, User32Case::MenuBarNotRelaid));
    };
    let dc = super::super::needs::window_dc(ctx, hwnd, None)?;
    let steps = vec![Step::Send(Send {
        hwnd,
        message: WM_UAHINITMENU,
        wparam: Param::Value(0),
        lparam: Param::Measure(Measure::Init { menu: menu.0, dc, flags }),
        check: Check::MenuInit(hwnd),
    })];
    seq::run(ctx, at.thread, steps, Done::MenuRect(Relaying { hwnd, item: item.0, rect: rect.get(), dc: Some(dc), at }))
}

/// 開いているポップアップのメニュー `menu` の項目 `item` の長方形 (画面の座標) を `rect` に書いて TRUE。
///
/// # 契約
/// - 拒む: 開いていないメニュー、範囲の外の項目は `End`
/// - 後: ポップアップのウィンドウの左上に項目の長方形を足したもの @test(sake::guests menubar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 番地に書けなければ access violation
fn popup_item_rect(ctx: &mut Ctx<'_, '_, User>, menu: Hmenu, item: u32, rect: Va) -> Result<Reply, End> {
    const API: &str = "GetMenuItemRect";
    let shown = ctx.dll().popup_showing(menu.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let row = *shown.rows.get(sake::guest::host_len(item)).ok_or(unsupported(API, User32Case::ItemOutOfRange))?;
    let window = ctx.dll().window(shown.hwnd.0).ok_or(state("メニューのウィンドウが無い"))?.window;
    let screen = sake_user32_core::popup::on_screen(sake_geom::Point { x: window.left, y: window.top }, row);
    let at = ctx.at();
    super::super::frame::write_rect(ctx, at, rect.get(), screen, 1)
}

/// GetMenuItemRect の続き (並べ直すときは WM_UAHINITMENU を送り終えた後)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Relaying {
    /// ウィンドウ。
    #[save(1)]
    hwnd: Hwnd,
    /// 最上段の項目の位置。
    #[save(2)]
    item: u32,
    /// 長方形を書く番地。
    #[save(3)]
    rect: u32,
    /// 並べ直すために作った DC (並べた行なら無い)。
    #[save(4)]
    dc: Option<Hgdi>,
    /// GetMenuItemRect を呼んだスレッドと番地。
    #[save(5)]
    at: At,
}

/// WM_UAHINITMENU を送り終えた: DC を消し、行を並べ直して覚え、項目の長方形を書く。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、[`bar_layout`] の拒む行、範囲の外の項目なら `End`
/// - 後: 作った DC を消し、ウィンドウの今の幅で並べた項目を覚え、[`item_rect`] の答え @test(sake::guests killmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を消した後で止まる
pub(crate) fn relaid(ctx: &mut Ctx<'_, '_, User>, relaying: Relaying) -> Result<Reply, End> {
    if let Some(dc) = relaying.dc {
        super::super::needs::discard_dc(ctx, dc);
    }
    let window = ctx.dll().window(relaying.hwnd.0).ok_or(unsupported(LAYOUT, User32Case::DestroyedWhileMeasuring))?;
    let width = window.window.right.saturating_sub(window.window.left);
    let (_, items, _) = bar_layout(ctx, relaying.hwnd, width)?;
    if let Some(placed) = ctx.dll_mut().windows.get_mut(relaying.hwnd).and_then(|window| window.menu.as_mut()) {
        placed.items = items.into_boxed_slice();
    }
    item_rect(ctx, relaying)
}

/// 並べた行の項目の長方形を画面の座標で書く。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、範囲の外の項目なら `End`
/// - 後: 最上段の項目の長方形 (画面の座標) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows)
fn item_rect(ctx: &mut Ctx<'_, '_, User>, relaying: Relaying) -> Result<Reply, End> {
    const API: &str = "GetMenuItemRect";
    let Some(window) = ctx.dll().window(relaying.hwnd.0) else {
        return Err(unsupported(API, User32Case::MissingWindow));
    };
    let Some(found) = usize::try_from(relaying.item).ok().and_then(|index| window.menu.as_ref().and_then(|placed| placed.items.get(index))) else {
        return Err(unsupported(API, User32Case::ItemOutOfRange));
    };
    let (left, top) = (window.window.left, window.window.top);
    let screen = on_screen(*found, Point { x: left, y: top });
    super::super::frame::write_rect(ctx, relaying.at, relaying.rect, screen, 1)
}

/// 幅 `width` のウィンドウ `hwnd` のメニューの行を並べる (覚えない)。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、[`widths`]・[`layout`] の拒むもの、様式の枠を測っていなければ `End`
/// - 後: ウィンドウの枠、行に並べた項目の長方形 (ウィンドウの左上からの座標)、行の全体の高さ @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows)
pub(super) fn bar_layout(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, width: i32) -> Result<(Insets, Vec<Rect>, i32), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(LAYOUT, User32Case::DestroyedWhileMeasuring))?;
    let handle = window.menu.as_ref().map(|menu| menu.handle).ok_or(unsupported(LAYOUT, User32Case::RemovedWhileMeasuring))?;
    let insets = super::super::frame::window_insets("DefWindowProcA", super::super::frame::era("DefWindowProcA", ctx.core())?, window)?;
    let item_widths: Vec<i32> = widths(ctx, handle)?.into_iter().map(|(_, item)| item).collect();
    let right = width.saturating_sub(insets.border);
    let strip = Strip { at: Point { x: insets.border, y: insets.top }, right, item_height: ITEM_HEIGHT };
    let Row { mut items, height } = layout(&item_widths, strip).map_err(|_| unsupported(LAYOUT, User32Case::ItemOverflowsRow))?;
    let menu = ctx.dll().menus.bar(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    if let Some(from) = menu.items.iter().position(|item| item.kind.has(MFT_RIGHTJUSTIFY))
        && let Some(tail) = items.get_mut(from..)
    {
        justify(tail, right);
    }
    Ok((insets, items, height))
}
