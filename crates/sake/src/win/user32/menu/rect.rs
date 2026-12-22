//! メニューの行の項目を並べることと GetMenuItemRect。
//!
//! Windows 実機 (guest/menu.golden・killmenu.golden) で測った規則:
//! - 項目は左から並べ、行の右から [`WRAP_ROOM`] の内に収まらない項目は次の行の左へ移る。行の高さは [`ITEM_HEIGHT`]。
//! - GetMenuItemRect は最上段の項目の長方形を画面の座標で書いて TRUE、最後のエラーは変えない。
//! - 位置で消したメニューを付けたウィンドウは並べた長方形を忘れ、次の GetMenuItemRect が手続きへ WM_UAHINITMENU を一度
//!   送ってから並べ直す (UAHMENU の旗は並べた印 0x800 だけ。WM_UAHMEASUREMENUITEM は送らない。並べ直した長方形は、続く DrawMenuBar の後と同じ)。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::super::frame::Insets;
use super::super::{Hwnd, Rect};
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::{BAR_EXTRA, INIT_RESULT, ITEM_HEIGHT, LAYOUT, Measure, WM_UAHINITMENU, WRAP_ROOM, widths};
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Region;
use crate::win::Reply;

/// メニューの行の長方形の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "GetMenuItemRect", get_menu_item_rect),
];

/// # 契約
/// - 拒む: 無いウィンドウ、ウィンドウのメニューでないメニュー、[`super::Menu::relaid_flags`] の拒む、並べた長方形を忘れた行、[`bar_layout`] の拒む行、DC を作れない、列を処理できない、範囲の外の項目なら `End`
/// - 後: 並べた長方形を忘れた行 (位置で消した後。Windows 実機 guest/killmenu.golden) は計る DC を作り、WM_UAHINITMENU (旗は [`super::Menu::relaid_flags`]。答えが 1 でなければ拒む) を送る列を始め、終われば [`relaid`] が並べ直して答える。並べた行は最上段の項目の長方形 (画面の座標) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_menu_item_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, menu, item, rect): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetMenuItemRect";
    let at = ctx.at();
    let Some(window) = ctx.dll().window(hwnd) else {
        return Err(unsupported(API, User32Case::MissingWindow));
    };
    let Some(placed) = window.menu.as_ref().filter(|placed| placed.handle == menu) else {
        return Err(unsupported(API, User32Case::NotWindowMenuBar));
    };
    if !placed.items.is_empty() {
        return item_rect(ctx, Relaying { hwnd: Hwnd(hwnd), item, rect, dc: None, at });
    }
    let Some(flags) = ctx.dll().menus.get(menu).and_then(super::Menu::relaid_flags) else {
        return Err(unsupported(API, User32Case::MenuBarNotRelaid));
    };
    let bounds = seq::window_bounds(ctx, Hwnd(hwnd))?;
    let dc = super::super::needs::window_dc(ctx, Hwnd(hwnd), Region::rect(bounds))?;
    let steps = vec![Step::Send(Send {
        hwnd: Hwnd(hwnd),
        message: WM_UAHINITMENU,
        wparam: Param::Value(0),
        lparam: Param::Measure(Measure::Init { menu, dc, flags }),
        check: Check::Equals(INIT_RESULT),
    })];
    seq::run(ctx, at.thread, steps, Done::MenuRect(Relaying { hwnd: Hwnd(hwnd), item, rect, dc: Some(dc), at }))
}

/// GetMenuItemRect の続き (並べ直すときは WM_UAHINITMENU を送り終えた後)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relaying {
    /// ウィンドウ。
    hwnd: Hwnd,
    /// 最上段の項目の位置。
    item: u32,
    /// 長方形を書く番地。
    rect: u32,
    /// 並べ直すために作った DC (並べた行なら無い)。
    dc: Option<Hgdi>,
    /// GetMenuItemRect を呼んだスレッドと番地。
    at: At,
}

/// WM_UAHINITMENU を送り終えた: DC を消し、行を並べ直して覚え、項目の長方形を書く。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、[`bar_layout`] の拒む行、範囲の外の項目なら `End`
/// - 後: 作った DC を消し、ウィンドウの今の幅で並べた項目を覚え、[`item_rect`] の答え @test(sake::guests killmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を消した後で止まる
pub(in crate::win::user32) fn relaid(ctx: &mut Ctx<'_, '_, User>, relaying: Relaying) -> Result<Reply, End> {
    if let Some(dc) = relaying.dc {
        super::super::needs::discard_lent(ctx, dc);
    }
    let window = ctx.dll().window(relaying.hwnd.0).ok_or(unsupported(LAYOUT, User32Case::DestroyedWhileMeasuring))?;
    let width = window.window.right.saturating_sub(window.window.left);
    let (_, items, _) = bar_layout(ctx, relaying.hwnd, width)?;
    if let Some(placed) = ctx.dll_mut().windows.get_mut(&relaying.hwnd).and_then(|window| window.menu.as_mut()) {
        placed.items = items.into_boxed_slice();
    }
    item_rect(ctx, relaying)
}

/// 並べた行の項目の長方形を画面の座標で書く。
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、範囲の外の項目なら `End`
/// - 後: 最上段の項目の長方形 (画面の座標) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn item_rect(ctx: &mut Ctx<'_, '_, User>, relaying: Relaying) -> Result<Reply, End> {
    const API: &str = "GetMenuItemRect";
    let Some(window) = ctx.dll().window(relaying.hwnd.0) else {
        return Err(unsupported(API, User32Case::MissingWindow));
    };
    let Some(found) = usize::try_from(relaying.item).ok().and_then(|index| window.menu.as_ref().and_then(|placed| placed.items.get(index))) else {
        return Err(unsupported(API, User32Case::ItemOutOfRange));
    };
    let (left, top) = (window.window.left, window.window.top);
    let screen = Rect { left: found.left.saturating_add(left), top: found.top.saturating_add(top), right: found.right.saturating_add(left), bottom: found.bottom.saturating_add(top) };
    super::super::frame::write_rect(ctx, relaying.at, relaying.rect, screen, 1)
}

/// 項目を左から並べる。`left`・`right` は行の左右の端、`top` は最初の行の上 (ウィンドウの左上からの座標)。
///
/// # 契約
/// - 拒む: 行の初めの項目が一つで行に収まらなければ `End`
/// - 後: 各項目の長方形と、メニューの行の全体の高さ (行の数 × ITEM_HEIGHT + 1)。項目は右が `right - WRAP_ROOM` を越えれば次の行の左へ移る @test(sake::guests menu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅と端はどの値でも (飽和の演算で並べるだけ)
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

/// 幅 `width` のウィンドウ `hwnd` のメニューの行を並べる (覚えない)。
///
/// 篩型で絞らない: 幅はウィンドウの長方形の差で、[`layout`] が全ての値を扱う
///
/// # 契約
/// - 拒む: ウィンドウかメニューの行が無い、[`widths`]・[`layout`] の拒むもの、様式の枠を測っていなければ `End`
/// - 後: ウィンドウの枠、行に並べた項目の長方形 (ウィンドウの左上からの座標)、行の全体の高さ @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows)
#[flux_rs::sig(fn(&Ctx<User>, Hwnd, i32) -> Result<(Insets, Vec<Rect>, i32), End>)]
pub(super) fn bar_layout(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, width: i32) -> Result<(Insets, Vec<Rect>, i32), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(LAYOUT, User32Case::DestroyedWhileMeasuring))?;
    let handle = window.menu.as_ref().map(|menu| menu.handle).ok_or(unsupported(LAYOUT, User32Case::RemovedWhileMeasuring))?;
    let insets = super::super::frame::window_insets("DefWindowProcA", window)?;
    let item_widths: Vec<i32> = widths(ctx, handle)?.into_iter().map(|(_, item)| item).collect();
    let (items, height) = layout(&item_widths, insets.border, insets.top, width.saturating_sub(insets.border))?;
    Ok((insets, items, height))
}
