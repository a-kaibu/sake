//! 子のウィンドウの非クライアント (縁と棒) の幅と描画。

use sake_user32_core::template::Styles;
use super::*;
pub(crate) use sake_user32_core::childframe::captioned_child;
use sake_user32_core::childframe::{self, Painter, insets};
pub(crate) use sake_user32_core::childframe::frame_style;

use sake_user32_core::bar::edged_fills;
use sake_user32_core::control::style::WS_EX_CLIENTEDGE;
use sake_user32_core::order::remeasure_flags;
use crate::api::{WM_GETMINMAXINFO, WM_NCCALCSIZE};

/// 子の作成の最初のメッセージ: 題名の欄のある子は、親のクライアントを最大化の広さにした WM_GETMINMAXINFO、他は WM_NCCREATE。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: 上のメッセージを送る @test(sake::guests childcaption::the_default_host_matches_windows) @test(sake::guests childwin::the_default_host_matches_windows)
pub(super) fn first_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, args: &[u32; 12]) -> Result<Reply, End> {
    let [ex_style, _, _, style, _, _, _, _, _, _, _, _] = *args;
    let then = |step| UserThen::Create { hwnd, step }.then();
    if captioned_child(Styles { style, ex_style }) {
        let area = ctx.dll().window(parent.0).ok_or(state("子の親が無い"))?.client().size();
        let insets = insets(Styles { style, ex_style }).map_err(|case| unsupported("CreateWindowExA", case))?;
        let info = crate::frame::min_max_within(ctx.dll().desktop.screen(), Size { width: area.width.cast_signed(), height: area.height.cast_signed() }, insets);
        return send(ctx, hwnd, WM_GETMINMAXINFO, Arg::Value(0), Arg::Block(info), then(CreateStep::MinMax));
    }
    send(ctx, hwnd, WM_NCCREATE, Arg::Value(0), Arg::Block(create_struct(args)), then(CreateStep::NcCreate))
}

/// 見える親 `parent` の中で子 `hwnd` を見せる段。題名の欄のある子は、題名の欄のアイコンを初めて尋ねる時に、尋ねた後で枠を測り直し、
/// 親をもう一度消す (guest/childcaption.golden)。
///
/// # 契約
/// - 拒む: 題名の欄のある子を、見せる間に描く親 (WS_CLIPCHILDREN) の中で見せるのは `ChildInShownParent`
/// - 後: [`reveal_steps`] の段に、上の段を続ける @test(sake::guests childcaption::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) fn revealed(user: &User, (hwnd, parent): (Hwnd, Hwnd), spot: Spot, drawing: Drawing, api: &'static str) -> Result<Vec<Step>, End> {
    let mut steps = reveal_steps(hwnd, parent, spot, drawing);
    let remeasured = remeasure_steps(user, hwnd, REVEAL_FLAGS | PLACED_FLAGS);
    if !remeasured.is_empty() {
        if drawing == Drawing::Now {
            return Err(unsupported(api, User32Case::ChildInShownParent));
        }
        steps.extend(remeasured);
        steps.extend([Step::Effect(Effect::Uncover { hwnd: parent, rect: spot.rect }), erase(parent)]);
    }
    Ok(steps)
}

/// 見せた子 `hwnd` の題名の欄のアイコンを初めて尋ね、枠を測り直す段。`changed` は見せた WM_WINDOWPOSCHANGED の旗。
///
/// # 契約
/// - 後: 題名の欄のある子でアイコンを尋ねていなければ、最後のエラーを 0 にして尋ね、WM_NCCALCSIZE を送る段。他は無し @test(sake::guests childcaption::the_default_host_matches_windows) @test(sake::guests childraise::the_default_host_matches_windows)
pub(crate) fn remeasure_steps(user: &User, hwnd: Hwnd, changed: u32) -> Vec<Step> {
    let captioned = user.window(hwnd.0).is_some_and(|child| captioned_child(Styles { style: child.style, ex_style: child.ex_style }));
    if !captioned || user.caption_icons.of(hwnd).asked() {
        return Vec::new();
    }
    let calc = Param::CalcSize { hwnd, after: 0, flags: remeasure_flags(changed) };
    vec![
        Step::Succeed,
        Step::AskIcons(hwnd),
        Step::Effect(Effect::Unmoved(hwnd)),
        crate::place::sending(hwnd, WM_NCCALCSIZE, Param::Value(1), calc, Check::CalcSize(hwnd)),
    ]
}

/// 役割 `role` のウィンドウの、非クライアントを描くかに関わる持ち主。
///
/// # 契約
/// - 後: ゲストのクラスは `Guest`、コンボの外の一行の入力欄は `LineEdit`、他は `Other` @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests editline::the_default_host_matches_windows)
const fn painter(role: &Role) -> Painter {
    match role {
        Role::Guest => Painter::Guest,
        Role::Control(control) if matches!(control.kind, crate::control::Kind::Edit { multiline: false, in_combo: false, .. }) => Painter::LineEdit,
        Role::Control(_) | Role::Derived(_) | Role::Dialog(_) | Role::Screen => Painter::Other,
    }
}

/// [`childframe::open_frame`] を、ウィンドウの役割で尋ねる。
///
/// # 契約
/// - 後: その答え @test(sake::guests paneshown::the_default_host_matches_windows) @test(sake::guests paneadd::the_default_host_matches_windows)
pub(crate) fn open_frame(user: &User, hwnd: Hwnd) -> bool {
    childframe::open_frame(&user.windows, hwnd, painter(user.roles.of(hwnd)))
}

/// 見える [`open_frame`] の子の枠を変える列の、WM_WINDOWPOSCHANGED の前の段: 親と子を描き直すものにして親を消す
/// (guest/paneadd.golden)。
///
/// # 契約
/// - 後: 開いた子なら上の二つの段、他は無し @test(sake::guests paneadd::the_default_host_matches_windows)
pub(crate) fn exposed_steps(user: &User, hwnd: Hwnd) -> Vec<Step> {
    let Some((old, Family::Child { parent, .. })) = user.window(hwnd.0).map(|window| (window.client(), window.family)) else { return Vec::new() };
    if !open_frame(user, hwnd) {
        return Vec::new();
    }
    vec![Step::Effect(Effect::Rebarred { hwnd, old }), erase(parent)]
}

/// [`childframe::barred`] を、ウィンドウの役割で尋ねる。
///
/// # 契約
/// - 後: その答え @test(sake::guests paneshown::the_default_host_matches_windows)
pub(crate) fn barred(user: &User, hwnd: Hwnd) -> bool {
    childframe::barred(&user.windows, hwnd, painter(user.roles.of(hwnd)))
}

/// 役割 `role` のウィンドウが [`childframe::edged_field`] か。
///
/// # 契約
/// - 後: その答え @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) const fn edged_field(window: &Window, role: &Role) -> bool {
    childframe::edged_field(window, painter(role))
}

/// [`childframe::framed_itself`] の子の WM_NCPAINT の既定の処理: 親の面に縁と横の棒を描く。
///
/// # 契約
/// - 拒む: [`child_fills`] の拒む様式と棒なら `End`
/// - 後: ウィンドウの長方形のうちクライアントの外を描き、0 @test(sake::guests childframe::the_default_host_matches_windows)
fn paint_frame(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("枠を描く子が無い"))?;
    let sake_geom::Size { width, height } = window.window.size();
    let at = crate::family::relative(ctx.dll(), window.family, window.window).ok_or(state("枠を描く子の親が無い"))?;
    let whole = Area::at(Point { x: i64::from(at.x), y: i64::from(at.y) }, Size { width: i64::from(width), height: i64::from(height) });
    let ops: Vec<Op> = if edged_field(window, ctx.dll().roles.of(hwnd)) {
        let mut ops = Vec::new();
        crate::control::look::sunken(&mut ops, whole);
        ops
    } else if window.ex_style == WS_EX_CLIENTEDGE && barred_list(ctx.dll(), hwnd, window) {
        let mut ops = Vec::new();
        let inside = crate::control::look::sunken(&mut ops, whole);
        let inks = Inks { frame: rgb(Color::WindowFrame), window: rgb(Color::Window) };
        let fills = edged_fills(window.style, ctx.dll().scrolls.of(hwnd).memory, inside, inks).ok_or(unsupported(api, User32Case::UnmeasuredStyleFrame))?;
        ops.extend(fills.into_iter().map(|(area, color)| Op::Fill(area, color)));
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
    user.window(hwnd).is_some_and(|window| window.visible() && crate::menu::init::has_row(user, Hwnd(hwnd)) || childframe::framed_itself(window, painter(user.roles.of(Hwnd(hwnd)))) || barred_list(user, Hwnd(hwnd), window) || edged_field(window, user.roles.of(Hwnd(hwnd))))
}

/// 見えるスクロールバーのある SysListView32 の子か。一覧の WM_NCPAINT の既定の処理はバーを描く (guest/listscroll.golden)。
fn barred_list(user: &User, hwnd: Hwnd, window: &Window) -> bool {
    matches!(user.inherited.get(&hwnd), Some(crate::inherited::Inherited::List(_))) && childframe::barred_window(window)
}

/// [`paints`] の窓の WM_NCPAINT の既定の処理: 子は自分の縁と棒、ほかはメニューの行。
///
/// # 契約
/// - 拒む: [`paint_frame`] と [`crate::defproc::nc_paint_menu`] の拒むもの
/// - 後: 描いて 0 @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows)
pub(crate) fn paint(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, region: u32) -> Result<Reply, End> {
    let frames = |window| childframe::framed_itself(window, painter(ctx.dll().roles.of(hwnd))) || barred_list(ctx.dll(), hwnd, window) || edged_field(window, ctx.dll().roles.of(hwnd));
    if ctx.dll().window(hwnd.0).is_some_and(frames) { paint_frame(ctx, api, hwnd) } else { crate::defproc::nc_paint_menu(ctx, api, hwnd, region) }
}

/// `window` の枠が、子なら [`insets`]、ほかは [`crate::frame::window_insets`] の測った形か。
///
/// # 契約
/// - 拒む: 測っていない枠なら `End`
/// - 後: 測った形 @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests childframe::the_default_host_matches_windows)
pub(crate) fn measured(ctx: &Ctx<'_, '_, User>, api: &'static str, (hwnd, window): (Hwnd, &Window)) -> Result<(), End> {
    if matches!(window.family, Family::Child { .. }) {
        insets(Styles { style: frame_style(&ctx.dll().windows, window), ex_style: window.ex_style }).map_err(|case| unsupported(api, case))?;
    } else {
        crate::frame::window_insets(api, crate::frame::era(api, ctx.core())?, window, ctx.dll().roles.of(hwnd))?;
    }
    Ok(())
}
