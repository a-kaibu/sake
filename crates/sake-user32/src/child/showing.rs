//! ゲストのクラスの子のウィンドウを見せる段と隠す段。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_user32_core::child::showing::{Below, Drawing, Shown, Showing, Unmeasured, showing};

use super::{PLACED_FLAGS, REVEAL_FLAGS, conceal_steps, erase, focused, frame_step, nonclient, placing, tell_parent};
use crate::User;
use crate::cases::User32Case;
use crate::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::seq::Words;
use sake_user32_core::wm::WM_SHOWWINDOW;
use crate::api::WM_DESTROY;
use crate::seq::{self, Done, Effect, Param, Send, Step};
use crate::{Hwnd, Rect};

/// 親 `parent` の子 `hwnd` を見せる段。
///
/// # 契約
/// - 拒む: 画面に見える親の中の [`showing`] の拒む子なら `LayeredShownChild` か `ChildInShownParent`。子か親が無ければ内部の不変条件の違反
/// - 後: 見えない親の中なら、WM_SHOWWINDOW (1) を送り WS_VISIBLE を立てる段 @test(sake::guests childdlg::the_default_host_matches_windows)。見える親の中なら、[`reveal_steps`] の段で、枠と背景は [`showing`] の時に描く @test(sake::guests childshow::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests clipmove::the_default_host_matches_windows)。それ自身も子の WS_CLIPCHILDREN の親の中なら、親は何も受け取らず、枠と背景をその場で描く @test(sake::guests sfxpress::the_default_host_matches_windows)
pub(crate) fn show_steps(user: &User, hwnd: Hwnd, parent: Hwnd, api: &'static str) -> Result<Vec<Step>, End> {
    if !user.windows.shown(parent) {
        return Ok(vec![Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })), Step::Effect(Effect::ShowChild(hwnd))]);
    }
    let above = user.window(parent.0).ok_or(state("子の親が無い"))?;
    let child = user.window(hwnd.0).ok_or(state("見せる子が無い"))?;
    let below = if user.windows.visible_descendants(hwnd).is_empty() { Below::Bare } else { Below::Filled };
    let shown = Shown { style: child.style, ex_style: child.ex_style, below, parent_style: above.style, parent_family: above.family };
    let way = showing(shown).map_err(|case| {
        unsupported(api, match case {
            Unmeasured::Transparent => User32Case::LayeredShownChild,
            Unmeasured::Nested => User32Case::ChildInShownParent,
        })
    })?;
    let spot = spot(user, hwnd)?;
    match way {
        Showing::Revealed(drawing) => return nonclient::revealed(user, (hwnd, parent), spot, drawing, api),
        Showing::Inline => {}
    }
    let mut steps = vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })),
        placing(hwnd, WM_WINDOWPOSCHANGING, [0; 4], REVEAL_FLAGS),
        Step::Effect(Effect::ShowChild(hwnd)),
    ];
    steps.extend(drawn_now(hwnd));
    steps.push(placing(hwnd, WM_WINDOWPOSCHANGED, spot.place, REVEAL_FLAGS | PLACED_FLAGS));
    steps.push(Step::Effect(Effect::Present(hwnd)));
    Ok(steps)
}

/// 見せた子 `hwnd` の枠と背景をその場で描く段。
///
/// # 契約
/// - 後: 子へ WM_NCPAINT、枠を描いた印、子へ WM_ERASEBKGND の段 @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
const fn drawn_now(hwnd: Hwnd) -> [Step; 3] {
    [frame_step(hwnd, Param::Value(1)), Step::Effect(Effect::Framed(hwnd)), erase(hwnd)]
}

/// 子の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    /// 長方形 (画面の座標)。
    pub rect: Rect,
    /// 親のクライアントの左上からの位置と大きさ。
    pub place: [i32; 4],
}

/// 子 `hwnd` の置き場所。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: 長方形と、親のクライアントの左上からの位置と大きさ @test(sake::guests childshow::the_default_host_matches_windows)
pub(crate) fn spot(user: &User, hwnd: Hwnd) -> Result<Spot, End> {
    let window = user.window(hwnd.0).ok_or(state("子のウィンドウが無い"))?;
    let corner = crate::family::relative(user, window.family, window.window).ok_or(state("子の親が無い"))?;
    let [_, _, width, height] = seq::position(window.window);
    Ok(Spot { rect: window.window, place: [corner.x, corner.y, width, height] })
}

/// 見える親 `parent` の中で、`spot` にある子 `hwnd` を見せる段。
///
/// # 契約
/// - 後: 子へ WM_SHOWWINDOW (1)・WM_WINDOWPOSCHANGING、見せる、親へ WM_ERASEBKGND、`drawing` が `Now` なら子へ WM_NCPAINT と WM_ERASEBKGND、子へ WM_WINDOWPOSCHANGED、面をホストへ見せる段。親と子の更新の領域は残る @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub(crate) fn reveal_steps(hwnd: Hwnd, parent: Hwnd, spot: Spot, drawing: Drawing) -> Vec<Step> {
    let Spot { rect, place } = spot;
    let mut steps = vec![
        Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })),
        placing(hwnd, WM_WINDOWPOSCHANGING, [0; 4], REVEAL_FLAGS),
        Step::Effect(Effect::ShowChild(hwnd)),
        Step::Effect(Effect::Uncover { hwnd: parent, rect }),
        erase(parent),
    ];
    match drawing {
        Drawing::Now => steps.extend(drawn_now(hwnd)),
        Drawing::Later => {}
    }
    steps.extend([placing(hwnd, WM_WINDOWPOSCHANGED, place, REVEAL_FLAGS | PLACED_FLAGS), Step::Effect(Effect::Present(parent))]);
    steps
}

/// 自分で壊す子の WM_UAHDESTROYWINDOW が戻った後に送る列: 親へ知らせ、WS_VISIBLE の子を隠す。見える親の中のボタンと Static は、隠す代わりに親を描き直す。
///
/// # 契約
/// - 拒む: フォーカスを中に持つ見える子か、フォーカスのある WS_VISIBLE の無い子 (Windows で測っていない) なら `End`
/// - 後: 親への WM_PARENTNOTIFY (WM_DESTROY、[`tell_parent`]) と、WS_VISIBLE なら [`hide_steps`] @test(sake::guests childdlg::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)。見える親の中の WS_VISIBLE のボタンと Static は、親を消し直す列 ([`crate::control::hide::change_shown`]) @test(sake::guests shownctl::the_default_host_matches_windows)
pub(crate) fn leave_steps(user: &User, hwnd: Hwnd, parent: Hwnd, id: u32) -> Result<Vec<Step>, End> {
    let mut steps = Vec::from_iter(tell_parent(user, hwnd, WM_DESTROY, id));
    if let Some((_, repaint)) = crate::control::hide::change_shown(user, hwnd, false) {
        // 見える親の中のボタンと Static は、手続きへ何も送らず親を描き直す (Windows 実機 guest/shownctl.golden の destroy)。
        steps.extend(repaint);
    } else if user.window(hwnd.0).is_some_and(super::Window::visible) {
        // フォーカスを中に持つ見える子を壊す形は測っていない。
        if user.windows.shown(hwnd) && crate::family::holds_focus(user, hwnd) {
            return Err(unsupported("DestroyWindow", User32Case::ChildInShownParent));
        }
        steps.extend(hide_steps(user, hwnd, parent)?);
    } else if focused(user, hwnd) {
        return Err(unsupported("DestroyWindow", User32Case::DestroyHiddenFocus));
    }
    Ok(steps)
}

/// ShowWindow(SW_SHOW) で、隠れたゲストのクラスの子 `hwnd` を親 `parent` の中で見せる。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: [`show_steps`] を送って 0 (前は隠れていた) を返す列を始める。最後のエラーは変えない @test(sake::guests childdlg::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(crate) fn show(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd) -> Result<Reply, End> {
    let steps = show_steps(ctx.dll(), hwnd, parent, "ShowWindow")?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// ShowWindow(SW_HIDE) で、親 `parent` の中の WS_VISIBLE のゲストのクラスの子 `hwnd` を隠す。
///
/// # 契約
/// - 拒む: 見える子自身にフォーカスがあるか、[`hide_steps`] の拒む形なら `End`
/// - 後: WM_SHOWWINDOW (0) を送り、WS_VISIBLE を下ろして 0x18 (前は WS_VISIBLE だった) を返す列を始める。最後のエラーは、フォーカスを移すときだけ 0 にする @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests dlgchild::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(crate) fn hide(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd) -> Result<Reply, End> {
    let thread = ctx.thread();
    // フォーカスのある見える子を隠す形は測っていない。子孫にあるフォーカスは残る (guest/sheettabs.golden)。
    if ctx.dll().windows.shown(hwnd) && focused(ctx.dll(), hwnd) {
        return Err(unsupported("ShowWindow", User32Case::ChildInShownParent));
    }
    let steps = hide_steps(ctx.dll(), hwnd, parent)?;
    seq::run(ctx, thread, steps, Done::Value(crate::input::api::WAS_VISIBLE))
}

/// 親 `parent` の子 `hwnd` を隠す段。
///
/// # 契約
/// - 拒む: 子か親が無ければ内部の不変条件の違反
/// - 後: WM_SHOWWINDOW (0) を送り、WS_VISIBLE を下ろす段。見えていれば、親が WS_CLIPCHILDREN でも [`conceal_steps`] (guest/mcivideo.golden の hide)。見えていなくて `hwnd` 自身にフォーカスがあれば親へ移す段を足す (子孫にあるフォーカスは残る。guest/childnest.golden の inner.hidden・child.hidden.focused) @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows)
fn hide_steps(user: &User, hwnd: Hwnd, parent: Hwnd) -> Result<Vec<Step>, End> {
    if !user.windows.shown(hwnd) {
        let mut steps = vec![Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: 0, lparam: 0 })), Step::Effect(Effect::HideChild(hwnd))];
        if focused(user, hwnd) {
            steps.push(Step::Focus(parent));
        }
        return Ok(steps);
    }
    Ok(conceal_steps(hwnd, parent, spot(user, hwnd)?))
}
