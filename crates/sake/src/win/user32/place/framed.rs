//! 隠れた枠つきの重なるウィンドウを置く SetWindowPos(SWP_NOZORDER | SWP_FRAMECHANGED) (体験版 9e38。guest/widewin.golden・restyle.golden)。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::family::WS_CHILD;
use crate::win::user32::frame::{WS_CAPTION, WS_POPUP};
use crate::win::user32::input::{Focused, Place, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activated_steps};
use crate::win::user32::seq::{self, Check, Done, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, User};

use super::{HWND_TOP, SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, WM_NCCALCSIZE, spanned};

/// 隠れたウィンドウを置いて枠を変える SetWindowPos の旗 (SWP_NOZORDER | SWP_FRAMECHANGED。Windows 実機 guest/widewin.golden)。
pub(super) const PLACE_FRAMED: u32 = SWP_NOZORDER | 0x0020;
/// 隠れたウィンドウを置いた WM_WINDOWPOSCHANGED の旗 (PLACE_FRAMED に SWP_NOREDRAW)。
const PLACED_FRAMED: u32 = PLACE_FRAMED | SWP_NOREDRAW;

/// 隠れたウィンドウを置く WINDOWPOS の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FramedFlags {
    /// WM_NCCALCSIZE の旗。
    pub(super) calc: u32,
    /// WM_WINDOWPOSCHANGED の旗 (クライアントの旗は、枠を変えた後の長方形から [`Param::Framed`] が足す)。
    pub(super) placed: u32,
}

/// 隠れたウィンドウを、位置 (`moved`) と大きさ (`sized`) のどちらを替えて置くかから、送る旗。枠を変えるので、[`super::relocation`] と
/// 違ってどちらも替わらなくても WM_NCCALCSIZE と WM_WINDOWPOSCHANGED を送る。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGED は [`PLACED_FRAMED`] に、大きさが替わらなければ SWP_NOSIZE、位置が替わらなければ SWP_NOMOVE を足した旗。WM_NCCALCSIZE はそれに SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足した旗 @kani(user_framed_flags) @test(sake::guests restyle::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽の組だけ
#[flux_rs::spec(fn(bool, bool) -> FramedFlags)]
pub(super) const fn framed_flags(moved: bool, sized: bool) -> FramedFlags {
    let placed = PLACED_FRAMED | if sized { 0 } else { SWP_NOSIZE } | if moved { 0 } else { SWP_NOMOVE };
    FramedFlags { calc: placed | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE, placed }
}

/// 置く前の隠れたウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Before {
    /// クライアントの大きさが 0。
    Unplaced,
    /// 大きさがあり、もう活性。
    Active,
    /// 大きさがあり、活性でない。
    Inactive,
}

/// SetWindowPos の SWP_NOZORDER | SWP_FRAMECHANGED で置けると測ったウィンドウか: 隠れた、題名の欄がありメニューの無い、
/// 親の無い重なるウィンドウを、クライアントの大きさが 0 のまま初めて置くか、もう活性のまま置き直す形 (`before`)。
///
/// # 契約
/// - 拒む: 見える、題名の欄の無いか重なるウィンドウでないかメニューのある、活性でなくクライアントの大きさが 0 でないなら、その場合 @kani(user_hidden_place_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(bool, u32, bool, Before) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn hidden_place_case(visible: bool, style: u32, menu: bool, before: Before) -> Result<(), User32Case> {
    if visible {
        return Err(User32Case::PosFrameVisible);
    }
    if style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != 0 || menu {
        return Err(User32Case::PosFrameOtherStyle);
    }
    match before {
        Before::Unplaced | Before::Active => Ok(()),
        Before::Inactive => Err(User32Case::PosFrameSizedClient),
    }
}

/// SetWindowPos(ウィンドウ, 後ろの窓は見ない, x, y, cx, cy, SWP_NOZORDER | SWP_FRAMECHANGED) で隠れたウィンドウを `rect` (左、上、
/// 幅、高さ) に置く。
///
/// Windows 実機 (guest/widewin.golden、他のアプリが前面): WM_WINDOWPOSCHANGING (渡した値。既定の処理が WM_GETMINMAXINFO を送る)、
/// WM_NCCALCSIZE (wParam 1)、最後のエラーを 0 にして、Z 順の WM_WINDOWPOSCHANGING、前面にしない活性化 (WM_ACTIVATEAPP・
/// WM_NCACTIVATE (0)・WM_ACTIVATE・フォーカス)、WM_WINDOWPOSCHANGED (隠れているので SWP_NOREDRAW を足す。既定の処理が WM_MOVE と
/// WM_SIZE を送る) の順に送る。ウィンドウは隠れたまま活性になり、見せるときの WM_SIZE と WM_MOVE はまだ送っていないまま残る。
/// もう活性なら (guest/restyle.golden: 様式から WS_VISIBLE を外して隠した後)、活性化の段を送らず、最後のエラーは位置か大きさが替わったときだけ、
/// 送り終えてから 0 にする。
///
/// # 契約
/// - 拒む: [`hidden_place_case`] の拒む形、活性でなく、他のアプリが前面でないか活性のウィンドウがあるときなら `End`
/// - 後: 移す先と、活性にするなら IME のウィンドウを並べ直す前 ([`crate::win::user32::Local::unsorted`]) であることを覚えて上の列を始め、TRUE @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn place_framed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let active = ctx.dll().desktop.activation.active() == Some(handle);
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let before = match (window.client.is_empty(), active) {
        (true, _) => Before::Unplaced,
        (false, true) => Before::Active,
        (false, false) => Before::Inactive,
    };
    hidden_place_case(window.visible, window.style, window.menu.is_some(), before).map_err(|case| unsupported(API, case))?;
    let to = spanned(rect);
    let (from, client) = (window.window, window.client);
    let (moved, sized) = ((from.left, from.top) != (to.left, to.top), from.size() != to.size());
    let flags = framed_flags(moved, sized);
    if !active && !ctx.dll().desktop.activation.other_app_front() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    if !active {
        ctx.dll_mut().local.unsorted = Some(handle);
    }
    ctx.dll_mut().placing.insert(handle, to);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let mut steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: HWND_TOP, rect, flags: PLACE_FRAMED }), Check::Nothing),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: flags.calc }, Check::CalcSize(handle)),
    ];
    if !active {
        steps.push(Step::Succeed);
        steps.extend(activated_steps(handle, Place::Hidden, Focused::Settled));
    }
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Framed { hwnd: handle, client, after: HWND_TOP, flags: flags.placed }, Check::Nothing));
    if moved || sized {
        steps.push(Step::Succeed);
    }
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
