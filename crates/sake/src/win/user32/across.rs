//! 同じプロセスの別のスレッドのウィンドウへの SetWindowPos・SetForegroundWindow (体験版 a3fd)。
//!
//! Windows 実機 (808、guest/otherwin.golden):
//! - SetWindowPos は、呼んだスレッドが WM_WINDOWPOSCHANGING などを持ち主のスレッドへ一つずつ送り、全ての答えの後に返る
//!   ([`super::sent::send_step`])。見せても活性にも前面にもならない。枠と背景は WM_SYNCPAINT の既定の処理が描く。
//! - SetForegroundWindow は待たずに返り、持ち主のスレッドが次にメッセージを取り出すときに活性化の列を処理する。

#[cfg(kani)]
mod proofs;

use kome::ThreadId;

use super::frame::{WS_CAPTION, WS_POPUP};
use super::input::api::OTHER_APP_WINDOW;
use super::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use super::input::{self, OTHER_APP_THREAD, Raise, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::family::WS_CHILD;
use super::place::{HWND_NOTOPMOST, Presence};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Hwnd, User};
use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::{Reply, state};

/// WM_SYNCPAINT。
pub(super) const WM_SYNCPAINT: u32 = 0x0088;
/// 見せたウィンドウの枠と背景の全体を描かせる WM_SYNCPAINT の wParam (Windows 実機)。
const SYNC_WHOLE: u32 = 4;
/// 測った SetWindowPos の旗 (SWP_SHOWWINDOW・SWP_NOSIZE・SWP_NOMOVE)。
const SWP_SHOW: u32 = 0x0043;
/// 見せ終えたときの WM_WINDOWPOSCHANGED の旗。
const SWP_SHOWN: u32 = 0x1000_1843;

/// 別のスレッドのウィンドウを見せる SetWindowPos の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reveal {
    /// 隠れたウィンドウを見せる。
    Shown,
    /// 見えて前面のウィンドウ: WM_WINDOWPOSCHANGING だけを送る。
    Again,
}

/// 後ろの窓 `after` と旗 `flags`、様式 `style`、メニューの有無、見え方から、別のスレッドのウィンドウを見せる形。
/// `alone` は、このアプリに活性のウィンドウが無く他のアプリが前面か。
///
/// # 契約
/// - 拒む: 測った形 (HWND_NOTOPMOST と 0x43、題名の欄のあるメニューの無い重なるウィンドウ、隠れていて `alone` か、見えて前面) の他は、その違い @kani(user_across_reveal)
/// - 後: 隠れていれば [`Reveal::Shown`]、見えて前面なら [`Reveal::Again`] @test(sake::guests otherwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32, bool, Presence, bool) -> Result<Reveal, User32Case>)]
pub(super) const fn reveal_case(after: u32, flags: u32, style: u32, menu: bool, presence: Presence, alone: bool) -> Result<Reveal, User32Case> {
    if after != HWND_NOTOPMOST {
        return Err(User32Case::OtherZOrder);
    }
    if flags != SWP_SHOW {
        return Err(User32Case::OtherSetWindowPosFlags);
    }
    if style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != 0 || menu {
        return Err(User32Case::AcrossOtherStyle);
    }
    match (presence, alone) {
        (Presence::Hidden, true) => Ok(Reveal::Shown),
        (Presence::Active, _) => Ok(Reveal::Again),
        (Presence::Hidden, false) | (Presence::Inactive, _) => Err(User32Case::AcrossOtherForeground),
    }
}

/// 別のスレッド `owner` のウィンドウ `hwnd` への SetWindowPos。
///
/// # 契約
/// - 拒む: 別のプロセスのウィンドウと [`reveal_case`] の拒むものは `Unsupported`
/// - 後: 隠れたウィンドウは、WM_WINDOWPOSCHANGING (渡した値)、見えるようにして Z 順の先頭へ、WM_SYNCPAINT、WM_WINDOWPOSCHANGED を
///   持ち主へ送って待ち、TRUE。活性にはしない。見えて前面なら WM_WINDOWPOSCHANGING だけ。最後のエラーは変えない (guest/otherwin.golden の show・show.again) @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, u32, [i32; 4], u32) -> Result<Reply, End>)]
pub(super) fn set_window_pos(ctx: &mut Ctx<'_, '_, User>, owner: ThreadId, hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    same_process(ctx, API, owner)?;
    let desktop = &ctx.dll().desktop;
    let alone = desktop.activation.other_app_front();
    let window = ctx.dll().window(hwnd.0).ok_or(state("動かすウィンドウが無い"))?;
    let presence = match (window.visible, desktop.activation.active() == Some(hwnd) && !desktop.activation.behind()) {
        (false, _) => Presence::Hidden,
        (true, false) => Presence::Inactive,
        (true, true) => Presence::Active,
    };
    let reveal = reveal_case(after, flags, window.style, window.menu.is_some(), presence, alone).map_err(|case| unsupported(API, case))?;
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    let changing = send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: OTHER_APP_WINDOW, rect, flags }));
    let steps = match reveal {
        Reveal::Again => vec![changing],
        Reveal::Shown => vec![
            changing,
            Step::Effect(Effect::Show(hwnd)),
            send(WM_SYNCPAINT, Param::Value(SYNC_WHOLE), Param::Value(0)),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: SWP_SHOWN }),
        ],
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// WM_SYNCPAINT の既定の処理: 枠 (WM_NCPAINT) と背景 (WM_ERASEBKGND) を描かせて 0。
///
/// # 契約
/// - 拒む: 見せたときの wParam ([`SYNC_WHOLE`]) の他は `Unsupported`
/// - 後: WM_NCPAINT (1) と WM_ERASEBKGND を送って 0。更新の領域は残り、後の WM_PAINT は背景を消さない (guest/otherwin.golden の show) @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn sync_paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, wparam: u32) -> Result<Reply, End> {
    if wparam != SYNC_WHOLE {
        return Err(unsupported("DefWindowProcA", User32Case::OtherSyncPaint));
    }
    let steps = vec![
        Step::Send(Send::values(hwnd, WM_NCPAINT, 1, 0)),
        Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }),
    ];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 別のスレッド `owner` のウィンドウ `hwnd` への SetForegroundWindow。
///
/// # 契約
/// - 拒む: 別のプロセスのウィンドウ、隠れたウィンドウ、他のアプリが前面でこのアプリに活性のウィンドウが無い状態の他、Z 順の先頭でないウィンドウは `Unsupported`
/// - 後: 持ち主へ活性化の列 (Z 順は変わらないので WM_WINDOWPOSCHANGED は無い) を積み、待たずに TRUE。最後のエラーは変えない (guest/otherwin.golden の foreground) @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前面へ来る印を付けた後で起こせずに止まる
/// - 順序: 印を付けてから列を積む
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd) -> Result<Reply, End>)]
pub(super) fn set_foreground(ctx: &mut Ctx<'_, '_, User>, owner: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetForegroundWindow";
    same_process(ctx, API, owner)?;
    let window = ctx.dll().window(hwnd.0).ok_or(state("前面にするウィンドウが無い"))?;
    if !window.visible {
        return Err(unsupported(API, User32Case::HiddenWindow));
    }
    let desktop = &ctx.dll().desktop;
    if !desktop.activation.other_app_front() || desktop.zorder.first() != Some(&hwnd) {
        return Err(unsupported(API, User32Case::AcrossOtherForeground));
    }
    let steps = input::activation_steps(ctx.dll(), hwnd, OTHER_APP_THREAD, Raise::Kept)?;
    ctx.dll_mut().desktop.activation.announce(hwnd);
    let (user, _, env) = ctx.parts();
    input::deliver(user, env, hwnd, steps)?;
    Ok(Reply::Return(TRUE))
}

/// 別のスレッド `owner` が呼んだスレッドと同じプロセスのものか確かめる。
///
/// # 契約
/// - 拒む: 別のプロセスのスレッドなら `Unsupported`。kome の失敗なら `End`
/// - 後: 同じプロセスのスレッド @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId) -> Result<(), End>)]
pub(super) fn same_process(ctx: &mut Ctx<'_, '_, User>, api: &'static str, owner: ThreadId) -> Result<(), End> {
    let process = ctx.process();
    if ctx.env().kernel.process_of(owner).map_err(End::from)? != process {
        return Err(unsupported(api, User32Case::OtherProcessWindow));
    }
    Ok(())
}
