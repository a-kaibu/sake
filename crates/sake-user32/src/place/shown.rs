//! 見える窓を置く形と、活性にせずに見せる形。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;

use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Effect, Param, Step};
use crate::{Hwnd, User};
use super::{Presence, ShownMove, sending, positioning, spanned, placed, WM_NCCALCSIZE, WM_NCPAINT, WM_ERASEBKGND, SWP_NOZORDER, HWND_TOP, SHOW_QUIET, Popup, Quiet, shown_move_case, quiet_show_case};

/// SetWindowPos(ウィンドウ, 後ろの窓は見ない, x, y, cx, cy, SWP_NOZORDER) で見えるポップアップを `rect` (左、上、幅、高さ) に置く。
///
/// Windows 実機 (guest/swpmove.golden): WM_WINDOWPOSCHANGING (渡した値、旗 SWP_NOZORDER、後ろの窓 NULL)、WM_NCCALCSIZE
/// (wParam 1、最初の長方形は新しい長方形)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (同じ値。既定の処理が WM_MOVE と
/// WM_SIZE を送る) の順に送り、クライアントの全体が更新の領域に残って (WM_PAINT が来る) TRUE、最後のエラーは送り終えてから 0。
/// 今の長方形と同じ長方形なら WM_WINDOWPOSCHANGING (同じ値) だけを送って TRUE、最後のエラーは変えない (pos2・pos3)。
///
/// # 契約
/// - 拒む: [`shown_move_case`] の拒む形、ポップアップでも長方形を変える WM_GETMINMAXINFO の範囲の形なら `End`
/// - 後: 移す先を覚えて上の列を始め、TRUE。同じ長方形なら WM_WINDOWPOSCHANGING の後に移す先を忘れる @test(sake::guests swpmove::the_default_host_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn move_shown(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let presence = match (window.visible(), ctx.dll().desktop.activation.active() == Some(handle)) {
        (false, _) => Presence::Hidden,
        (true, false) => Presence::Inactive,
        (true, true) => Presence::Active};
    let target = spanned(rect);
    let popup = Popup { presence, style: window.style, menu: ctx.dll().bars.has(handle), client_empty: window.client().is_empty(), unchanged: target == window.window };
    let shape = shown_move_case(popup).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let changing = positioning(handle, HWND_TOP, rect, SWP_NOZORDER);
    if matches!(shape, ShownMove::Same) {
        return seq::run(ctx, at.thread, vec![changing, Step::Effect(Effect::Unplace(handle))], Done::Value(TRUE));
    }
    let steps = vec![
        changing,
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: SWP_NOZORDER }, Check::CalcSize(handle)),
        Step::Effect(Effect::Invalidate(handle)),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        placed(handle, SWP_NOZORDER),
        Step::Succeed,
    ];
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// [`SHOW_QUIET`] で見せた WM_WINDOWPOSCHANGED の旗 (SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE と、見えるようになった印。Windows 実機)。
const SHOWN_QUIET: u32 = SHOW_QUIET | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE | 0x1000_0000;

/// SetWindowPos([`SHOW_QUIET`]) でウィンドウを活性にせずに見せる。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`quiet_show_case`] の拒む形なら `End`
/// - 後: WM_WINDOWPOSCHANGING (渡した位置と大きさ `given`) を送り、見えていればそれで終えて最後のエラーを変えない。隠れていれば見せて WM_WINDOWPOSCHANGED を送り、まだならアイコンを尋ねる。どちらも TRUE @test(sake::guests toolpopup::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn show_quiet(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, given: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let alone = ctx.dll().windows.keys().all(|other| *other == handle || !ctx.dll().windows.shown(*other));
    quiet_show_case(Quiet { style: window.style, menu: ctx.dll().bars.has(handle), empty: window.window.size() == sake_geom::Size { width: 0, height: 0 }, alone }).map_err(|case| unsupported(API, case))?;
    let visible = window.visible();
    let mut steps = vec![positioning(handle, HWND_TOP, given, SHOW_QUIET)];
    if !visible {
        steps.push(Step::Effect(Effect::ShowInPlace(handle)));
        steps.push(placed(handle, SHOWN_QUIET));
        steps.push(Step::AskIcons(handle));
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}
