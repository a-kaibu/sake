//! 枠 (クライアントの外) の既定の処理: 当たり、WM_NCACTIVATE、WM_NCPAINT、WM_NCCALCSIZE。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake_user32_core::template::Styles;

use super::HTMENU;
use crate::cases::User32Case;
use crate::retrieve::HTCLIENT;
use crate::seq::{self, Done, Step};
use crate::{Hwnd, Point, Rect, User};

/// HTNOWHERE。
const HTNOWHERE: u32 = 0;

/// WM_NCHITTEST の既定の処理: クライアントの中は HTCLIENT、枠の中はメニューの行か枠の当たり、外は HTNOWHERE。
///
/// # 契約
/// - 拒む: 枠の当たりを測っていないウィンドウなら `End`
/// - 後: 上の答え @test(sake::guests menubar::the_default_host_matches_windows)
pub(super) fn hit_test(ctx: &Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, pt: Point, frame: Rect, client_rect: Rect) -> Result<Reply, End> {
    if client_rect.contains(pt) {
        return Ok(Reply::Return(HTCLIENT));
    }
    if !frame.contains(pt) {
        return Ok(Reply::Return(HTNOWHERE));
    }
    let era = crate::frame::era(api, ctx.core())?;
    // メニューの行は HTMENU (guest/menubar.golden)。指した項目の絵は描けないので、メニューを絵を描かずに開く実行だけ。
    if ctx.dll().draws_no_menus()
        && let Some(window) = ctx.dll().window(handle.0).filter(|_| ctx.dll().bars.has(handle))
    {
        let insets = crate::frame::window_insets(api, era, window, ctx.dll().roles.of(handle))?;
        let row = sake_user32_core::popup::Framed { frame, client: client_rect, border: insets.border, top: insets.top }.menu_row();
        if row.contains(pt) {
            return Ok(Reply::Return(HTMENU));
        }
    }
    let hit = ctx.dll().window(handle.0).and_then(|window| crate::frompoint::default_hit(window, ctx.dll().bars.has(handle), era, pt));
    hit.map(Reply::Return).ok_or(unsupported(api, User32Case::NcHitTestOnFrame))
}

/// WM_NCACTIVATE の既定の処理: メニューの行のあるウィンドウは、wParam が 0 なら非活性の色で、他は活性の色で
/// メニューの行を描いて ([`crate::menu::draw_steps`]) TRUE (Windows 実機 guest/showframed.golden)。メニューの行の無い
/// ウィンドウは、見えるかどうかによらず、題名の欄を用意する ([`crate::caption::ask_icons`]): 題名の欄とシステムメニューのあるウィンドウで最初の WM_NCACTIVATE だけが WM_GETICON を
/// ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送って TRUE (wParam に依らない)、二度目からは何も送らずに TRUE (起こされた子のプロセスでも同じ: guest/fgchain.golden。guest/ncactcap.golden・
/// showpopcap.golden・showpoparea.golden)。題名の欄の用意がプロセスで最初なら最後のエラーを 0 にする。道具のウィンドウ ([`crate::frame::tool_window`]) は尋ねない (guest/ownedtool.golden)。項目の無いメニューの行は描かず非活性の印も立てない (guest/menulazy.golden)。他は何もせず TRUE。
///
/// # 契約
/// - 拒む: [`crate::menu::draw_steps`] の拒むもの なら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests hidfocus::the_default_host_matches_windows) @test(sake::guests ncactcap::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn nc_activate(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    if ctx.dll().window(handle.0).is_some_and(|window| !ctx.dll().bars.has(handle) && crate::frame::tool_window(Styles { style: window.style, ex_style: window.ex_style })) {
        return Ok(Reply::Return(TRUE));
    }
    match ctx.dll().window(handle.0).map(|_| crate::menu::init::has_row(ctx.dll(), handle)) {
        // 題名の欄のアイコンをまだ尋ねていなければ、隠れていても見せるところでも、初めの WM_UAHINITMENU の後に尋ねる
        // (guest/swpmenu.golden・guest/fullwin.golden の show)。
        Some(true) => {
            let mut steps = crate::menu::draw_steps(ctx, handle, wparam == 0)?;
            steps.insert(1, Step::AskIcons(handle));
            seq::run(ctx, at.thread, steps, Done::Value(TRUE))
        }
        Some(false) => {
            let steps = crate::caption::ask_icons(ctx.dll_mut(), handle);
            // 二度目からは何も送らないので、列を始めない。
            if steps.is_empty() { Ok(Reply::Return(TRUE)) } else { seq::run(ctx, at.thread, steps, Done::Value(TRUE)) }
        }
        None => Ok(Reply::Return(TRUE)),
    }
}

/// メニューの行のある見えるウィンドウの WM_NCPAINT の既定の処理: 全体 (wParam 1) を描くときも領域を描くとき (メニューの行が
/// 領域の外でも。guest/fullwin.golden の widen) も、活性のウィンドウなら活性の色でメニューの行を描いて 0 (Windows 実機
/// guest/showframed.golden。前面でない活性のウィンドウも活性の色。持ち主にした箱の後ろの持ち主は非活性の色)。
///
/// # 契約
/// - 前: `handle` はメニューの行のある見えるウィンドウ @caller
/// - 拒む: wParam が 1 でも領域のハンドルでもない、[`crate::menu::set::inactive_row`] の拒むウィンドウ、[`crate::menu::draw_steps`] の拒むものなら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
pub(crate) fn nc_paint_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    if wparam != 1 && !crate::needs::is_region(ctx, wparam) {
        return Err(unsupported(api, User32Case::PartialNcPaintWithMenu));
    }
    let inactive = crate::menu::set::inactive_row(ctx, api, handle)?;
    let steps = crate::menu::draw_steps(ctx, handle, inactive)?;
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// WM_NCCALCSIZE の既定の処理: `lparam` の (wParam が 1 なら NCCALCSIZE_PARAMS の最初の) 長方形
/// (ウィンドウの長方形) をクライアントの長方形に縮める。メニューつきのウィンドウは、メニューの行を計るメッセージを送って
/// 並べてから、メニューの行も除いて縮める ([`crate::menu::calc_size`])。
///
/// # 契約
/// - 拒む: wParam が 0 と 1 でないか、題名の欄が無くポップアップでもないメニューつきのウィンドウの wParam 1 で今のウィンドウの長方形と違う長方形か、ウィンドウの様式の枠を測っていないか、子でないウィンドウの枠の内側がスクロールバーより大きくないか、子の枠の内側の幅か高さが負なら `End`
/// - 後: 無いウィンドウには 0。題名の欄のあるウィンドウと棒のあるゲストのクラスの子の wParam 0 は最後のエラーを 0 にする @test(sake::guests childwinw::the_default_host_matches_windows)。メニューつきのウィンドウは計るメッセージの列を始める。他は長方形を枠とスクロールバーの幅だけ縮め、枠がなくても逆転した辺を補正して書き、0。読み書きできなければ access violation @test(sake::translated guest::frame::the_translated_run_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後、書く途中か、計る DC を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn nc_calc_size(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    if wparam > 1 {
        return Err(unsupported(api, User32Case::NcCalcSizeOtherWparam));
    }
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(Reply::Return(0)) };
    // 最小化したウィンドウのクライアントは、左上の空の長方形 (guest/minimize.golden)。
    if ctx.dll().iconics.minimized(hwnd) {
        let rect = match ctx.read_or_raise::<super::Rect>(Va::new(lparam))? {
            Ok(rect) => rect,
            Err(reply) => return Ok(reply),
        };
        let at = ctx.at();
        return crate::frame::write_rect(ctx, at, lparam, Rect { right: rect.left, bottom: rect.top, ..rect }, 0);
    }
    // 項目の無いメニューのウィンドウには、メニューの行が無い (Windows 実機 guest/vclform.golden の nccreate.setmenu.empty)。
    // ゲストのクラスの子のウィンドウの枠 (guest/childwin.golden・ownedtool.golden・childmove.golden。枠を変える間の wParam 1 は guest/richview.golden)。
    let insets = if matches!(window.family, crate::Family::Child { .. }) {
        // 元の手続きが自分で棒を描く欄と一覧は、見えていても測った (guest/wizmemo.ja-golden の move・listplain.golden)。
        let style = if ctx.dll().roles.of(hwnd).draws_bars() || crate::child::nonclient::open_frame(ctx.dll(), hwnd) { sake_user32_core::control::calc::Bit { mask: crate::api::WS_VISIBLE, on: false }.applied(window.style) } else { crate::child::nonclient::frame_style(&ctx.dll().windows, window) };
        crate::child::insets(sake_user32_core::template::Styles { style, ex_style: window.ex_style }).map_err(|case| unsupported(api, case))?
    } else {
        crate::frame::window_insets(api, crate::frame::era(api, ctx.core())?, window, ctx.dll().roles.of(hwnd))?
    };
    let menu = ctx.dll().bars.handle(hwnd).filter(|_| crate::menu::init::has_row(ctx.dll(), hwnd));
    let (current, style, child) = (window.window, window.style, matches!(window.family, crate::Family::Child { .. }));
    let captioned = crate::frame::captioned(window.style);
    let popup = window.style & crate::frame::WS_POPUP != 0;
    let barred_child = matches!(window.family, crate::Family::Child { .. }) && matches!(ctx.dll().roles.of(hwnd), crate::Role::Guest) && window.style & (crate::child::WS_VSCROLL | crate::child::WS_HSCROLL) != 0;
    // 題名の欄のあるウィンドウの wParam 0 の既定の処理は、初めに最後のエラーを 0 にする (Windows 実機 guest/createerr.golden の
    // second・menuicon.golden の w2〜w5: スレッドに他のウィンドウがあるときの作成)。
    // その前に WM_NCCREATE の中の SetMenu が枠を変えていれば変えない (guest/vclform.golden)。棒のあるゲストのクラスの子も同じ (guest/childwinw.golden)。RichEdit を引き継いだ欄は変えない (guest/rich20.golden・ctltwo.golden)。
    let first = ctx.dll_mut().paints.get_mut(hwnd).is_some_and(|paint| paint.border.prepare());
    if first && wparam == 0 && (captioned || barred_child) {
        ctx.set_last_error(sake_user32_core::childframe::sizing_error(style))?;
    }
    let rect = match ctx.read_or_raise::<super::Rect>(Va::new(lparam))? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    if let Some(menu) = menu {
        // wParam 1 は、枠の変わった (SetMenu・DrawMenuBar の SWP_FRAMECHANGED) 今の長方形 (guest/setmenu.golden) と、題名の欄の
        // あるウィンドウの新しい長方形 (guest/swpmenu.golden・formmenu.golden) と、題名の欄の無いポップアップの新しい長方形
        // (guest/fullpop.golden) だけを測った。
        if wparam != 0 && rect != current && !captioned && !popup {
            return Err(unsupported(api, User32Case::NcCalcSizeMenuWindow));
        }
        return crate::menu::calc_size(ctx, hwnd, menu, lparam, rect);
    }
    let at = ctx.at();
    let client = sake_user32_core::child::client_after_bars(insets.client(rect), style, child).ok_or(unsupported(api, User32Case::ScrollBarWiderThanClient))?;
    crate::frame::write_rect(ctx, at, lparam, client, 0)
}
