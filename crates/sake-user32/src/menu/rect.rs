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
use super::{BAR_EXTRA, ITEM_HEIGHT, LAYOUT, Measure, WM_UAHINITMENU, WRAP_ROOM, widths};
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地に書けなければ access violation
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (表を引くだけ)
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
/// - 変える: ctx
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

/// 右寄せ (MFT_RIGHTJUSTIFY) の初めの項目から後ろの項目 `items` を、後ろから順に右の端 `right` へ詰める。行の上下は変えない。
///
/// Windows 実機 (guest/menuright.golden) は、後ろから詰めた位置と並べた位置を符号の無い数として比べ、大きいときだけ移す。
/// 折り返した前の行の項目は、詰めた位置が左の端より左になれば負の位置へ移り、0 以上で並べた位置より左なら動かない。
///
/// # 契約
/// - 後: 幅と上下は変えない。最後の行の項目は右の端まで詰める @test(sake::guests menuright::the_default_host_matches_windows)
///
/// 篩型で絞らない: 端と長方形はどの値でも (飽和の演算で移すだけ)
fn justify(items: &mut [Rect], right: i32) {
    let mut edge = right;
    for item in items.iter_mut().rev() {
        let width = item.right.saturating_sub(item.left);
        let left = edge.saturating_sub(width);
        if left.cast_unsigned() > item.left.cast_unsigned() {
            item.left = left;
            item.right = edge;
        }
        edge = left;
    }
}

/// 項目を左から並べる。`at` は行の左端 (`left`) と最初の行の上 (`top`)、`right` は行の右端 (ウィンドウの左上からの座標)。
///
/// # 契約
/// - 拒む: 行の初めの項目が一つで行に収まらなければ `End`
/// - 後: 各項目の長方形と、メニューの行の全体の高さ (行の数 × ITEM_HEIGHT + 1)。項目は右が `right - WRAP_ROOM` を越えれば次の行の左へ移る @test(sake::guests menu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅と端はどの値でも (飽和の演算で並べるだけ)
pub fn layout(widths: &[i32], at: Point<i32>, right: i32) -> Result<(Vec<Rect>, i32), End> {
    let Point { x: left, y: top } = at;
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
pub(super) fn bar_layout(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, width: i32) -> Result<(Insets, Vec<Rect>, i32), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(LAYOUT, User32Case::DestroyedWhileMeasuring))?;
    let handle = window.menu.as_ref().map(|menu| menu.handle).ok_or(unsupported(LAYOUT, User32Case::RemovedWhileMeasuring))?;
    let insets = super::super::frame::window_insets("DefWindowProcA", super::super::frame::era("DefWindowProcA", ctx.core())?, window)?;
    let item_widths: Vec<i32> = widths(ctx, handle)?.into_iter().map(|(_, item)| item).collect();
    let right = width.saturating_sub(insets.border);
    let (mut items, height) = layout(&item_widths, Point { x: insets.border, y: insets.top }, right)?;
    let menu = ctx.dll().menus.bar(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    if let Some(from) = menu.items.iter().position(|item| item.kind.has(MFT_RIGHTJUSTIFY))
        && let Some(tail) = items.get_mut(from..)
    {
        justify(tail, right);
    }
    Ok((insets, items, height))
}
