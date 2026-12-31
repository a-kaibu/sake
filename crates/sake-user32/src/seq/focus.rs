//! フォーカスを移す・外す段。

use crate::seq::Words;
use super::Effect;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::focus::{Focus, Gain, Gained, Notice, Refused, again, discard, gain, lose};
use kome::ThreadId;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::{Hwnd, Role, User};
use sake_user32_core::dialog::state::{Dialogs, Mode};

use super::{API, Done, ISC_SHOWUIALL, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS, run};

impl User {
    /// ウィンドウ `hwnd` かその親のどれかが、輪の終わったプロパティシートか。
    ///
    /// # 契約
    /// - 後: 親を辿った中に、値を覚えた [`Mode::Sheet`] のダイアログがあれば真 @test(sake::guests sheetowned::the_default_host_matches_windows)
    pub(crate) fn in_ended_sheet(&self, hwnd: Hwnd) -> bool {
        let mut at = Some(hwnd);
        while let Some(window) = at {
            if self.modal(window).is_some_and(|one| one.mode == Mode::Sheet && one.ended.is_some()) {
                return true;
            }
            at = self.parent_of(window);
        }
        false
    }
}

/// フォーカスの移りの知らせ `notices` を段にする。
///
/// # 契約
/// - 後: 知らせの順の段。受け継いだ入力欄でなければ問いの段は無い @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows)
fn steps(user: &User, notices: impl IntoIterator<Item = Notice>) -> Vec<Step> {
    let send = |hwnd, message, wparam, lparam| Step::Send(Send::values(hwnd, Words { message, wparam, lparam }));
    let mut steps = Vec::new();
    for notice in notices {
        match notice {
            Notice::Succeed => steps.push(Step::Succeed),
            Notice::InvalidHandle => steps.push(Step::Error(WinError::INVALID_HANDLE)),
            Notice::InvalidParameter => steps.push(Step::Error(WinError::INVALID_PARAMETER)),
            Notice::Kill { from, next } => steps.push(send(from, WM_KILLFOCUS, next, 0)),
            Notice::Context { at, gained } => steps.push(send(at, WM_IME_SETCONTEXT, u32::from(gained), ISC_SHOWUIALL)),
            Notice::KeepStatus(hwnd) => steps.push(Step::Effect(Effect::StatusOpen(hwnd))),
            Notice::Ask(hwnd) => steps.extend(crate::derived::asked(user, hwnd)),
            Notice::Set { at, previous } => steps.push(send(at, WM_SETFOCUS, previous, 0)),
        }
    }
    steps
}

/// 呼んだスレッドのフォーカス。列が無ければ持たない。
fn held(user: &User, thread: ThreadId) -> Focus {
    user.queues.get(&thread).map_or_default(|queue| queue.focus)
}

/// フォーカスを `hwnd` へ移す段。知らせの順は [`sake_user32_core::focus::gain`]。
///
/// # 契約
/// - 拒む: 入力文脈を外したウィンドウへの別のウィンドウからの移動、またはキューを作れなければ `End`
/// - 後: 既にそのウィンドウなら何もしない。フォーカスの無いところから得るときは、版 6 のクラスの問いにフォーカスを覚えさせ ([`crate::derived::Queries::focus`])、最初のダイアログの準備を済ませる ([`crate::frame::MetricsOnce::focused`]) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    super::super::msg::ensure_queue_in(ctx, thread)?;
    let mut slot = held(ctx.dll(), thread);
    let user = ctx.dll();
    let wanted = Gain {
        to: hwnd,
        behind: user.desktop.activation.behind(),
        to_detached: user.ime_detached(hwnd),
        from_detached: slot.hwnd().is_some_and(|current| user.ime_detached(current)),
        from_ended_sheet: slot.hwnd().is_some_and(|current| user.in_ended_sheet(current)),
        shown: user.window(hwnd.0).is_some_and(crate::Window::visible),
        partner: user.desktop.partner_word(),
    };
    let gained = gain(&mut slot, &mut ctx.dll_mut().marks, wanted).map_err(refused)?;
    let queue = super::super::msg::queue(ctx.dll_mut(), thread)?;
    queue.focus = slot;
    let notices = match gained {
        Gained::Kept => Vec::new(),
        Gained::Moved(notices) => notices,
        Gained::First(notices) => {
            queue.ime_started = true;
            let queries = &mut ctx.dll_mut().local.class_queries;
            *queries = queries.focus();
            ctx.dll_mut().local.metrics.focused();
            notices
        }
    };
    Ok(steps(ctx.dll(), notices))
}

/// フォーカスを移せない訳の、呼び出しを止める形。
fn refused(refused: Refused) -> End {
    let case = match refused {
        Refused::Detached => User32Case::FocusDetached,
        Refused::Behind => User32Case::UnfocusBehind,
    };
    unsupported(API, case)
}

/// `hwnd` が活性のままで、スレッドにフォーカスが無ければ [`focus`]。
///
/// # 契約
/// - 拒む: [`focus`] の拒むものなら `End`
/// - 後: 上の動きの段。活性でないかフォーカスがあれば空 @test(sake::guests showpopcap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn focus_if_none(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let active = ctx.dll().desktop.activation.active() == Some(hwnd);
    let none = ctx.dll().queues.get(&thread).is_none_or(|queue| queue.focus.hwnd().is_none());
    if active && none { focus(ctx, thread, hwnd) } else { Ok(Vec::new()) }
}

/// `hwnd` が imm32 で入力文脈を外したウィンドウなら、フォーカスを移して ERROR_INVALID_HANDLE になった最後のエラーを 0 に戻す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 外したウィンドウなら最後のエラーは 0、他は変えない @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
pub(super) fn settle(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    if ctx.dll().ime_detached(hwnd) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// フォーカスを `hwnd` へ移す段 `steps` に、終わりの最後のエラーの扱い ([`settle`] と同じ) を足したもの。
///
/// # 契約
/// - 後: 入力文脈を外したウィンドウなら `steps` の後に [`Step::Succeed`]、他は `steps` のまま @test(sake::guests showpopcap::the_default_host_matches_windows)
pub(super) fn settled(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, mut steps: Vec<Step>) -> Vec<Step> {
    if ctx.dll().ime_detached(hwnd) {
        steps.push(Step::Succeed);
    }
    steps
}

/// 活性のウィンドウの中の `hwnd` へフォーカスを移し、前のフォーカスを答える (SetFocus)。
///
/// # 契約
/// - 拒む: 移す段の拒むもの
/// - 後: 前のフォーカス (無ければ 0) を返す、フォーカスを移す列を始める。フォーカスの無いところから隠れたボタンへ移すと、終わりの最後のエラーは ERROR_INVALID_HANDLE (guest/bootdlg.golden の setfocus.null・guest/ctlpaint.golden の focus.first) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(crate) fn refocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let before = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd());
    // フォーカスの無いところから移すときは、移す前に最後のエラーを 0 にする (guest/nullfocus.golden)。
    let mut steps: Vec<Step> = before.is_none().then_some(Step::Succeed).into_iter().collect();
    steps.push(Step::Focus(hwnd));
    let user = ctx.dll();
    let button = matches!(user.roles.of(hwnd), Role::Control(control) if control.kind.presses());
    if before.is_none() && button && !user.windows.shown(hwnd) {
        steps.push(Step::Error(WinError::INVALID_HANDLE));
    }
    run(ctx, thread, steps, Done::Value(before.map(|before| before.0).absent(Absent::Unset, 0)))
}

/// SetFocus が活性を移した後の、`hwnd` へのフォーカス。活性の移りで既に `hwnd` にあっても、そのウィンドウ自身から移し直す
/// (Windows 実機 guest/setfocusowner.golden)。
///
/// # 契約
/// - 拒む: [`refocus`] の拒むもの
/// - 後: 既に `hwnd` にあれば WM_KILLFOCUS・WM_IME_SETCONTEXT (0 と 1)・WM_SETFOCUS をそのウィンドウへ送り `hwnd` を返し、他は [`refocus`] @test(sake::guests setfocusowner::the_default_host_matches_windows) @test(sake::guests hidfocus::the_default_host_matches_windows)
pub(crate) fn focus_after_activation(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    if ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) != Some(hwnd) {
        return refocus(ctx, thread, hwnd);
    }
    let steps = steps(ctx.dll(), again(hwnd));
    run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// フォーカスを外す段 (新しいフォーカスはこのスレッドに無い。[`lose`])。
///
/// # 契約
/// - 後: 焦点があれば外して知らせる段。無ければ何もしない @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) fn unfocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let partner = ctx.dll().desktop.partner_word();
    let Some(queue) = ctx.dll_mut().queues.get_mut(&thread) else { return Vec::new() };
    let notices = lose(&mut queue.focus, partner);
    steps(ctx.dll(), notices)
}

/// フォーカスを外し (SetFocus(NULL)。[`sake_user32_core::focus::release`])、前のフォーカスを答える。活性のウィンドウは変えない。
///
/// # 契約
/// - 拒む: フォーカスがあって、このアプリが他のアプリの後ろにいるか、入力文脈を外したウィンドウなら `End`
/// - 後: 外す段の列を始め、前のフォーカス (無ければ 0) を返す @test(sake::guests nullfocus::the_default_host_matches_windows)
pub(crate) fn release(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    let user = ctx.dll();
    let mut slot = held(user, thread);
    let behind = user.desktop.activation.behind();
    let Some((current, notices)) = sake_user32_core::focus::release(&mut slot, behind, |hwnd| user.ime_detached(hwnd)).map_err(refused)? else {
        return Ok(Reply::Return(0));
    };
    super::super::msg::queue(ctx.dll_mut(), thread)?.focus = slot;
    let steps = steps(ctx.dll(), notices);
    run(ctx, thread, steps, Done::Value(current.0))
}

/// フォーカスを WM_KILLFOCUS を送らずに外す段 ([`discard`])。
///
/// # 契約
/// - 後: フォーカスがあれば外して知らせる段。無ければ何もしない @test(sake::guests showframed::the_default_host_matches_windows)
pub(super) fn drop_focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(queue) = ctx.dll_mut().queues.get_mut(&thread) else { return Vec::new() };
    let notices = discard(&mut queue.focus);
    steps(ctx.dll(), notices)
}
