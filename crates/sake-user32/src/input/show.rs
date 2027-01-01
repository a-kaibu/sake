//! 活性のまま隠れているウィンドウを見せる列。

#[cfg(kani)]
mod proofs;

use sake_gdi32::windowed::{Reach, WindowSurfaces};
use super::api::{OTHER_APP_WINDOW, SWP_SHOW, SWP_SHOWN, WM_ERASEBKGND, WM_NCPAINT, WM_SHOWWINDOW};
use super::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, size_and_move};
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::menu::init::init_step;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};
use sake::win::{Reply, state};

/// Z 順がもう変わらないウィンドウなら [`SWP_SHOWN`] に足す旗 SWP_NOZORDER (Windows 実機 guest/swpmenu.golden・bootdlg.golden)。
const SWP_NOZORDER: u32 = 0x0004;
/// 前面のウィンドウ (日本語版 Windows の 808 で、前面を取れたときの guest/swpmenu.c の出力) か、一度見せて活性のまま様式で隠した
/// ウィンドウ (前面でなくても。guest/restyle.golden の reshow) なら更に足す旗。
const SWP_SHOWN_FOREGROUND: u32 = 0x4000_0000;

/// もう活性のウィンドウを見せ終えたときの WM_WINDOWPOSCHANGED の旗。IME のウィンドウをもう並べてあれば (`sorted`) Z 順は変わらず、
/// SetWindowPos で活性にしてから初めて Z 順を渡すなら ([`crate::Local::unsorted`]) 並べ直すので変わる。
/// `restyled` は一度見せてから様式の書き換えで隠したか。
///
/// # 契約
/// - 拒む: 並べ直すのに前面 (`behind` が偽) なら測っていないので、その場合 @kani(user_shown_flags)
/// - 後: 上の旗 @kani(user_shown_flags) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
const fn shown_flags(sorted: bool, behind: bool, restyled: bool) -> Result<u32, User32Case> {
    let shown = if restyled || !behind { SWP_SHOWN | SWP_SHOWN_FOREGROUND } else { SWP_SHOWN };
    match (sorted, behind) {
        (true, _) => Ok(shown | SWP_NOZORDER),
        (false, true) => Ok(shown),
        (false, false) => Err(User32Case::ShowActiveOtherForm),
    }
}

/// もう活性の、隠れたウィンドウを SW_SHOW か SW_SHOWNORMAL で見せる (体験版 4025 は隠れたままの SetWindowPos が、2037 は子への SetFocus が
/// 活性にした)。Windows 実機 (guest/swpmenu.golden・bootdlg.golden・widewin.golden・showsized.golden) の順: WM_SHOWWINDOW、(最後のエラーを 0 に)、
/// WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED、メニューの行があれば
/// WM_UAHINITMENU (WM_SIZE と WM_MOVE をまだ送っていなければその後に送る。guest/showchildren.golden)、無ければまだ送っていない WM_SIZE と WM_MOVE (送ってあれば無い。体験版 4025 の全画面のポップアップ。guest/fullpop.golden・restyle.golden)。活性化は済んでいるので送らず、前面も変えない。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドの、隠れた活性のウィンドウ @caller
/// - 拒む: [`shown_flags`] の拒む組なら `End`
/// - 後: 上の順の列を始めて 0 (前は隠れていた) を返す。IME のウィンドウを並べ直す前 ([`crate::Local::unsorted`]) なら、並べ直したことにする @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests showsized::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows) @test(sake::guests showchildren::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
pub(super) fn show_active(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let menu = ctx.dll().bars.has(handle);
    let pending = ctx.dll().marks.size_pending(handle);
    let client = ctx.dll().window(handle.0).ok_or(state("見せるウィンドウが無い"))?.client();
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let last = match (menu, pending) {
        (true, false) => vec![init_step(handle), Step::Effect(Effect::Arranged)],
        (false, true) => {
            ctx.dll_mut().marks.set_size_pending(handle, false);
            size_and_move(handle, client).into()
        }
        // 隠れたまま動かして WM_SIZE と WM_MOVE を送ってあれば、何も続けない (guest/fullpop.golden の show)。
        (false, false) => vec![Step::Effect(Effect::Arranged)],
        // メニューの行の下の大きさをまだ送っていなければ、メニューの準備の後に送る (guest/showchildren.golden の focused)。
        (true, true) => {
            ctx.dll_mut().marks.set_size_pending(handle, false);
            std::iter::once(init_step(handle)).chain(size_and_move(handle, client)).collect()
        }
    };
    let restyled = ctx.under().windows.style_hidden(handle);
    let sorts = ctx.dll_mut().local.unsorted.take_if(|unsorted| *unsorted == handle).is_some();
    let shown = shown_flags(!sorts, ctx.dll().desktop.activation.behind(), restyled).map_err(|case| unsupported("ShowWindow", case))?;
    let mut steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0), Check::Succeed),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_SHOW }), Check::Nothing),
        Step::Effect(Effect::Show(handle)),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: shown }, Check::Nothing),
    ];
    steps.extend(last);
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// 最上位のウィンドウ `hwnd` を、描き直しを求めずに見えるものにする (様式の書き換えと SWP_NOREDRAW)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を立て、Z 順の先頭へ置く。更新の領域は変えない @test(sake::guests bgiwin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut WindowSurfaces, Hwnd) -> Result<(), End>)]
pub(crate) fn reveal_unpainted(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Result<(), End> {
    user.windows.set_visible(surfaces, hwnd, Reach::Shown).ok_or(state("見せるウィンドウが無い"))?;
    user.raise(hwnd);
    Ok(())
}

/// 最上位のウィンドウ `hwnd` を見えるものにする ([`reveal_family`])。
///
/// # 契約
/// - 拒む: クライアントに面積のある WS_CLIPCHILDREN で WS_VISIBLE の子があれば `End`。[`reveal_family`] の拒むもの
/// - 後: [`reveal_family`] @test(sake::guests showtree::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows) @test(sake::guests showpopinit::the_default_host_matches_windows)
/// - 失敗: 変えうる user — WS_VISIBLE を立てた後で、更新の領域を作る先祖が無いと分かって止まる
#[flux_rs::spec(fn(&mut User, &mut WindowSurfaces, Hwnd) -> Result<(), End>)]
pub(super) fn reveal(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Result<(), End> {
    let window = user.windows.get(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
    // 子を切り抜くかは、クライアントに面積があるときだけ描くものを変える (guest/showpopinit.golden)。
    let clipped = window.style & super::super::frame::WS_CLIPCHILDREN != 0 && !window.client().is_empty();
    if clipped && window.children.iter().any(|child| user.window(child.0).is_some_and(super::super::Window::visible)) {
        return Err(unsupported("ShowWindow", User32Case::ClippedChildren));
    }
    reveal_family(user, surfaces, hwnd)?;
    user.marks.set_shown(hwnd);
    // ShowWindow で見せたゲストのクラスの子孫は、最初の WM_PAINT の始めに WM_NCPAINT を受ける (guest/showtree.golden)。
    for child in user.windows.descendants(hwnd) {
        if *user.roles.of(child) == crate::Role::Guest
            && let Some(paint) = user.paints.get_mut(child)
        {
            paint.border.shown(true);
        }
    }
    Ok(())
}

/// 最上位のウィンドウ `hwnd` を、子孫のクラスを問わず、WS_VISIBLE の子も一緒に見えるものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を立て、見える子孫と共に全体を更新の領域にして消去を求める (重なりの順は呼ぶ側が決める) @test(sake::guests formshow::the_default_host_matches_windows) @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる user — WS_VISIBLE を立てた後で、更新の領域を作る先祖が無いと分かって止まる
#[flux_rs::spec(fn(&mut User, &mut WindowSurfaces, Hwnd) -> Result<(), End>)]
pub(super) fn reveal_family(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Result<(), End> {
    user.windows.set_visible(surfaces, hwnd, Reach::Shown).ok_or(state("見せるウィンドウが無い"))?;
    user.invalidate_family(hwnd).ok_or(state("見せるウィンドウが無い"))?;
    // 縁のある一行の入力欄は、最初の WM_PAINT の始めに枠を描く (Windows 実機 guest/editline.golden の edged)。
    for child in user.windows.descendants(hwnd) {
        if let Some(window) = user.windows.get(&child)
            && crate::child::nonclient::edged_field(window, user.roles.of(child))
            && let Some(paint) = user.paints.get_mut(child)
        {
            paint.border.shown(true);
        }
    }
    Ok(())
}

/// ウィンドウ `hwnd` を見えないものにし、描き直しを待つものを忘れる。`reach` は隠れ方。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None` で何も変えない
/// - 後: WS_VISIBLE を下ろし、更新の領域・消去の求め・枠の描き直しの求めを空にする @test(sake::guests swphide::the_default_host_matches_windows) @test(sake::guests childmove::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut WindowSurfaces, Hwnd, Reach) -> Option<()>)]
pub(super) fn put_out(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd, reach: Reach) -> Option<()> {
    user.windows.set_visible(surfaces, hwnd, reach)?;
    let paint = user.paints.get_mut(hwnd)?;
    paint.update.take();
    paint.erase = false;
    paint.border.painted();
    Some(())
}

/// 最上位のウィンドウ `hwnd` を見えないものにする (メッセージは送らない)。`reach` は隠れ方で、様式の書き換えで隠すと、前に得た DC の描ける
/// 範囲は残る。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を下ろし、更新の領域と消去の求めを空にする (重なりの順は変わらない) @test(sake::guests swphide::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut WindowSurfaces, Hwnd, Reach) -> Result<(), End>)]
pub(super) fn conceal(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd, reach: Reach) -> Result<(), End> {
    put_out(user, surfaces, hwnd, reach).ok_or(state("隠すウィンドウが無い"))?;
    user.desktop.lower(hwnd);
    Ok(())
}
