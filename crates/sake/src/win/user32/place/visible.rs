//! 見えるウィンドウの MoveWindow。

use super::{HWND_TOP, MOVE_FLAGS, Presence, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, WS_CHILD, positioning, sending, spanned};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::input::WM_WINDOWPOSCHANGED;
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Step};
use crate::win::user32::{Hwnd, Rect, User};

/// CS_VREDRAW | CS_HREDRAW。
const CS_REDRAW: u32 = 0x0003;

/// 見えるウィンドウの MoveWindow の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum VisibleMove {
    /// 今の長方形と同じ: WM_WINDOWPOSCHANGING だけを送る。
    Same,
    /// クライアントが動いて広がる。
    Grown,
}

/// MoveWindow の移す先の長方形と今の長方形の関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Target {
    /// 今と同じ長方形。
    Same,
    /// クライアントの左上が動き、幅と高さのどちらも縮まずに広がる ([`client_grows`])。
    Grows,
    /// 他 (縮むか、大きさが同じか、左上が動かない)。
    Other,
}

/// 見えるウィンドウの MoveWindow で測った形か: 活性で (`presence`)、題名の欄とメニューのあるポップアップ (`style`・`menu`。子の
/// 無いウィンドウ) を、描き直しを求めて (`repaint`)、今と同じ長方形か広がる長方形 (`target`) へ動かす形
/// (guest/fullwin.golden の widen・again)。
///
/// # 契約
/// - 拒む: 題名の欄が無いかメニューが無いかポップアップでない、描き直しを求めない、活性でない、縮むか動かないなら、その場合 @kani(user_visible_move_case)
/// - 後: 測った形
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, bool, Presence, Target) -> Result<VisibleMove, User32Case>)]
pub(in crate::win::user32) const fn visible_move_case(style: u32, menu: bool, repaint: bool, presence: Presence, target: Target) -> Result<VisibleMove, User32Case> {
    if style & crate::win::user32::frame::WS_CAPTION != crate::win::user32::frame::WS_CAPTION || style & (crate::win::user32::frame::WS_POPUP | WS_CHILD) != crate::win::user32::frame::WS_POPUP || !menu {
        return Err(User32Case::MoveVisibleOtherWindow);
    }
    if !repaint {
        return Err(User32Case::MoveWithoutRepaint);
    }
    match (presence, target) {
        (Presence::Hidden | Presence::Inactive, _) => Err(User32Case::MoveVisibleInactive),
        (Presence::Active, Target::Same) => Ok(VisibleMove::Same),
        (Presence::Active, Target::Grows) => Ok(VisibleMove::Grown),
        (Presence::Active, Target::Other) => Err(User32Case::MoveVisibleShrinks),
    }
}

/// クライアントの長方形が `old` から `new` へ、左上が動き、幅と高さのどちらも縮まずどちらかが広がるか。
///
/// # 契約
/// - 後: 左上が違い、幅と高さがどちらも前以上で、大きさが違えば真 @kani(user_client_grows)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rect, Rect) -> bool)]
pub(in crate::win::user32) fn client_grows(old: Rect, new: Rect) -> bool {
    let ((width, height), (wide, tall)) = (old.size(), new.size());
    (old.left, old.top) != (new.left, new.top) && wide >= width && tall >= height && (wide, tall) != (width, height)
}

/// 見えるウィンドウを `rect` (左、上、幅、高さ) へ動かす (MoveWindow)。
///
/// Windows 実機 (guest/fullwin.golden の widen・again): WM_WINDOWPOSCHANGING (渡した値、旗 SWP_NOZORDER | SWP_NOACTIVATE) を
/// 送り、長方形が今と同じならそれで終える (最後のエラーは変えない)。違えば WM_NCCALCSIZE (wParam 1)、WM_NCPAINT (wParam は
/// 枠とクライアントの広がった所の、画面に見える領域)、WM_ERASEBKGND (広がった所だけ)、WM_WINDOWPOSCHANGED (既定の処理が
/// WM_MOVE と WM_SIZE を送る)、メニューの行の WM_UAHINITMENU の順に送り、最後のエラーを 0 にし、カーソルの下のウィンドウへ
/// WM_MOUSEMOVE を作る。前のクライアントの画素は新しいクライアントの左上に残る ([`crate::win::user32::grow`])。
///
/// # 契約
/// - 拒む: [`visible_move_case`] の拒む形、大きさが変わると全体を描き直すクラス (CS_HREDRAW・CS_VREDRAW)、子のあるウィンドウなら `End`
/// - 後: 移す先を覚えて上の列を始め、TRUE。同じ長方形なら WM_WINDOWPOSCHANGING の後に移す先を忘れる @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 4], bool) -> Result<Reply, End>)]
pub(in crate::win::user32) fn move_visible(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, rect: [i32; 4], repaint: bool) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let at = ctx.at();
    let handle = Hwnd(hwnd);
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let target = spanned(rect);
    let mut insets = crate::win::user32::frame::window_insets(API, crate::win::user32::frame::era(API, ctx.core())?, window)?;
    if window.menu.is_some() {
        // 前の行の高さ (幅が広がれば行は増えない)。
        insets.top = window.client.top.saturating_sub(window.window.top);
    }
    let presence = if ctx.dll().desktop.activation.active() == Some(handle) { Presence::Active } else { Presence::Inactive };
    let change = if target == window.window {
        Target::Same
    } else if client_grows(window.client, insets.client(target)) {
        Target::Grows
    } else {
        Target::Other
    };
    let shape = visible_move_case(window.style, window.menu.is_some(), repaint, presence, change).map_err(|case| unsupported(API, case))?;
    let redrawn = ctx.dll().local.classes.get(&window.atom).is_none_or(|class| class.style & CS_REDRAW != 0);
    if redrawn || !window.children.is_empty() {
        return Err(unsupported(API, User32Case::MoveVisibleOtherWindow));
    }
    let before = window.client.size();
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let changing = positioning(handle, HWND_TOP, rect, MOVE_FLAGS);
    let steps = match shape {
        VisibleMove::Same => vec![changing, Step::Effect(Effect::Unplace(handle))],
        VisibleMove::Grown => vec![
            changing,
            send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: MOVE_FLAGS | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE }, Check::CalcSize(handle)),
            Step::Effect(Effect::Grown { hwnd: handle, before }),
            send(WM_NCPAINT, Param::Repaint(handle), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: HWND_TOP, flags: MOVE_FLAGS }, Check::Nothing),
            crate::win::user32::menu::init::init_step(handle),
            Step::Succeed,
            Step::Effect(Effect::Arranged),
        ],
    };
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
