//! 見えるウィンドウの枠を変える SetWindowPos (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER)。体験版
//! 113f は題名の画面を描いた後、活性の見えるウィンドウに HWND_NOTOPMOST と HWND_TOP で呼ぶ。
//!
//! Windows 実機 (guest/reframeshown.golden・movequiet.golden の visible) の決まり:
//! - 隠れたウィンドウの列 ([`super::frame_request`]) の WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の間に、WM_NCPAINT (領域は、枠と描き直しを
//!   待つ領域の、画面に見える所) と WM_ERASEBKGND (DC は待つ領域だけに描ける。空でも送る) を送る。旗に SWP_NOREDRAW は付かない。
//! - クライアントの画素は残り、待つ領域も残る (WM_PAINT は後で来る)。最後のエラーは変えない。

use super::{Reframe, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, positioning, sending};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::input::WM_WINDOWPOSCHANGED;
use crate::win::user32::seq::{self, Check, Done, Param, Step};
use crate::win::user32::{Hwnd, Rect, User};

/// 見えるウィンドウ `hwnd` の枠を `request` の形で変える。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`crate::win::user32::reshape::reshape_case`] の拒む形、最前面のウィンドウ、0x233 の他の旗なら `End`
/// - 後: 移す先を今の長方形にし、このモジュールの始めに書いた列を始めて TRUE @test(sake::guests reframeshown::the_default_host_matches_windows) @test(sake::guests movequiet::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Reframe) -> Result<Reply, End>)]
pub(super) fn reframe_shown(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, request: Reframe) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let thread = ctx.at().thread;
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if request.requested != super::REFRAME_KEEP_OWNER || window.ex_style & super::WS_EX_TOPMOST != 0 {
        return Err(unsupported(API, User32Case::VisibleWindow));
    }
    crate::win::user32::reshape::reshape_case(ctx.dll(), hwnd, window).map_err(|case| unsupported(API, case))?;
    let (rect, client) = (window.window, window.client);
    ctx.dll_mut().placing.insert(hwnd, rect);
    let Reframe { requested, after, calc, placed, .. } = request.shown();
    let steps = vec![
        positioning(hwnd, after, [0; 4], requested),
        sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after, flags: calc }, Check::CalcSize(hwnd)),
        Step::SameClient { hwnd, client },
        sending(hwnd, WM_NCPAINT, Param::Repaint(hwnd), Param::Value(0), Check::Nothing),
        sending(hwnd, WM_ERASEBKGND, Param::UpdateDc, Param::Value(0), Check::Erase(hwnd)),
        sending(hwnd, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Reshaped { hwnd, after, flags: placed, since: client }, Check::Nothing),
    ];
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// [`Step::SameClient`] の中身: 見えるウィンドウの WM_NCCALCSIZE の答えが、クライアントを変えていないか。
///
/// # 契約
/// - 拒む: クライアントが `client` と違えば (画素の運び方を測っていない) `End`
/// - 後: 同じか、手続きがウィンドウを壊していれば `Ok(())` @test(sake::guests reframeshown::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, Hwnd, Rect) -> Result<(), End>)]
pub(in crate::win::user32) fn same_client(user: &User, hwnd: Hwnd, client: Rect) -> Result<(), End> {
    if user.window(hwnd.0).is_some_and(|window| window.client != client) {
        return Err(unsupported("SetWindowPos", User32Case::ReframeShownClient));
    }
    Ok(())
}
