//! 子のウィンドウの非クライアント (縁と棒) の幅と描画。

use super::*;
use crate::frame::{WS_CAPTION, WS_EX_WINDOWEDGE, WS_SYSMENU, WS_THICKFRAME, WS_VSCROLL};

/// 題名の欄と大きさの枠とシステムメニューのある子 (guest/childcaption.golden) か。棒の幅は枠に含まない。
pub(crate) const fn captioned_child(style: u32, ex_style: u32) -> bool {
    let framed = WS_CHILD | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME;
    style & framed == framed && style & !(framed | WS_VISIBLE | WS_CLIP | WS_VSCROLL | CLASS_STYLES) == 0 && ex_style & !WS_EX_WINDOWEDGE == 0
}

/// CreateWindowExA の引数 `args` に足す拡張の様式: 題名の欄のある子には WS_EX_WINDOWEDGE が足され、CREATESTRUCT にも現れる。
///
/// # 契約
/// - 後: [`captioned_child`] なら先頭の拡張の様式に WS_EX_WINDOWEDGE を足し、他は変えない @test(sake::guests childcaption::the_default_host_matches_windows)
pub(super) const fn styled(args: [u32; 12]) -> [u32; 12] {
    let [ex_style, class_name, title, style, x, y, cx, cy, parent, id, instance, param] = args;
    let ex_style = if captioned_child(style, ex_style) { ex_style | WS_EX_WINDOWEDGE } else { ex_style };
    [ex_style, class_name, title, style, x, y, cx, cy, parent, id, instance, param]
}

/// WS_EX_TOOLWINDOW (子の枠には現れない)。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

/// 測った様式 `style`・拡張の様式 `ex_style` の子の枠の幅。
///
/// # 契約
/// - 拒む: WS_BORDER と WS_EX_CLIENTEDGE を共に持つか、WS_CHILD の無いか、WS_VISIBLE・WS_DISABLED・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP・WS_GROUP・WS_BORDER・WS_VSCROLL・WS_HSCROLL・クラスの様式 (下の 16 ビット) の他の様式か、WS_VISIBLE と棒を共に持つ様式か、WS_EX_CLIENTEDGE・WS_EX_CONTROLPARENT・WS_EX_TRANSPARENT・WS_EX_NOPARENTNOTIFY・WS_EX_TOOLWINDOW の他の拡張の様式なら `ChildStyle`
/// - 後: WS_BORDER なら四辺に 1 の枠 (guest/childframe.golden)。四辺に、WS_EX_CLIENTEDGE なら 2 (guest/ownedtool.golden の first)、無ければ 0 (guest/childwin.golden、WS_TABSTOP は guest/childnest.golden、WS_GROUP は guest/sheetinit.golden、WS_EX_TOOLWINDOW は guest/rebar6.golden)。棒の幅は含まない @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests sheetinit::the_default_host_matches_windows) @kani(user_child_insets)
pub(crate) const fn insets(style: u32, ex_style: u32) -> Result<Insets, User32Case> {
    let styled = style & !(WS_VISIBLE | WS_DISABLED | WS_CLIP | WS_BARS | WS_TABSTOP | WS_GROUP | WS_BORDER | CLASS_STYLES) == WS_CHILD;
    let extended = ex_style & !(WS_EX_CLIENTEDGE | WS_EX_CONTROLPARENT | WS_EX_TRANSPARENT | WS_EX_NOPARENTNOTIFY | WS_EX_TOOLWINDOW) == 0;
    let bordered = style & WS_BORDER != 0;
    if captioned_child(style, ex_style) {
        let border = crate::frame::FrameEra::sizing();
        return Ok(Insets { border, top: border.saturating_add(crate::frame::captioned_insets(0).top), edge: 0 });
    }
    if !styled || !extended || style & WS_VISIBLE != 0 && style & WS_BARS != 0 || bordered && ex_style & WS_EX_CLIENTEDGE != 0 {
        return Err(User32Case::ChildStyle);
    }
    let edge = if ex_style & WS_EX_CLIENTEDGE != 0 { CLIENT_EDGE } else { 0 };
    let border = if bordered { 1 } else { 0 };
    Ok(Insets { border, top: border, edge })
}

/// 自分の縁か棒を描く子か: 見えるゲストのクラスの子で、WS_BORDER か棒の様式を持つもの。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests childframe::the_default_host_matches_windows)
const fn framed_itself(window: &Window, role: &Role) -> bool {
    matches!(window.family, Family::Child { .. }) && matches!(role, Role::Guest) && window.visible() && (window.style & WS_BORDER != 0 || window.style & WS_BARS != 0)
}

/// 見える、縁 (WS_EX_CLIENTEDGE) のある一行の入力欄か。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) const fn edged_field(window: &Window, role: &Role) -> bool {
    matches!(role, Role::Control(control) if matches!(control.kind, crate::control::Kind::Edit { multiline: false, in_combo: false, .. }))
        && window.ex_style == WS_EX_CLIENTEDGE && window.visible()
}

/// [`framed_itself`] の子の WM_NCPAINT の既定の処理: 親の面に縁と横の棒を描く。
///
/// # 契約
/// - 拒む: [`child_fills`] の拒む様式と棒なら `End`
/// - 後: ウィンドウの長方形のうちクライアントの外を描き、0 @test(sake::guests childframe::the_default_host_matches_windows)
fn paint_frame(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("枠を描く子が無い"))?;
    let (width, height) = window.window.size();
    let at = crate::family::relative(ctx.dll(), window.family, window.window).ok_or(state("枠を描く子の親が無い"))?;
    let whole = Area::at(Point { x: i64::from(at.x), y: i64::from(at.y) }, Size { width: i64::from(width), height: i64::from(height) });
    let ops: Vec<Op> = if edged_field(window, ctx.dll().roles.of(hwnd)) {
        let mut ops = Vec::new();
        crate::control::look::sunken(&mut ops, whole);
        ops
    } else {
        let inks = Inks { frame: rgb(Color::WindowFrame), window: rgb(Color::Window) };
        let fills = child_fills(window.style, ctx.dll().scrolls.of(hwnd).memory, whole, inks).ok_or(unsupported(api, User32Case::UnmeasuredStyleFrame))?;
        fills.into_iter().map(|(area, color)| Op::Fill(area, color)).collect()
    };
    let dc = crate::needs::frame_dc(ctx, hwnd, whole)?;
    crate::needs::draw_look(ctx, dc, &ops)?;
    crate::needs::discard_dc(ctx, dc);
    crate::needs::present(ctx, hwnd);
    Ok(Reply::Return(0))
}

/// 見える `hwnd` の非クライアントを描くものがあるか: メニューの行か、子の自分の縁と棒。
///
/// # 契約
/// - 後: どちらかがあれば真 @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows)
pub(crate) fn paints(user: &User, hwnd: u32) -> bool {
    user.window(hwnd).is_some_and(|window| window.visible() && crate::menu::init::has_row(user, Hwnd(hwnd)) || framed_itself(window, user.roles.of(Hwnd(hwnd))) || edged_field(window, user.roles.of(Hwnd(hwnd))))
}

/// [`paints`] の窓の WM_NCPAINT の既定の処理: 子は自分の縁と棒、ほかはメニューの行。
///
/// # 契約
/// - 拒む: [`paint_frame`] と [`crate::defproc::nc_paint_menu`] の拒むもの
/// - 後: 描いて 0 @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows)
pub(crate) fn paint(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, region: u32) -> Result<Reply, End> {
    let frames = |window| framed_itself(window, ctx.dll().roles.of(hwnd)) || edged_field(window, ctx.dll().roles.of(hwnd));
    if ctx.dll().window(hwnd.0).is_some_and(frames) { paint_frame(ctx, api, hwnd) } else { crate::defproc::nc_paint_menu(ctx, api, hwnd, region) }
}

/// `window` の枠が、子なら [`insets`]、ほかは [`crate::frame::window_insets`] の測った形か。
///
/// # 契約
/// - 拒む: 測っていない枠なら `End`
/// - 後: 測った形 @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests childframe::the_default_host_matches_windows)
pub(crate) fn measured(ctx: &Ctx<'_, '_, User>, api: &'static str, (hwnd, window): (Hwnd, &Window)) -> Result<(), End> {
    if matches!(window.family, Family::Child { .. }) {
        insets(window.style, window.ex_style).map_err(|case| unsupported(api, case))?;
    } else {
        crate::frame::window_insets(api, crate::frame::era(api, ctx.core())?, window, ctx.dll().roles.of(hwnd))?;
    }
    Ok(())
}
