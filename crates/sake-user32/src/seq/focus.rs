//! フォーカスを移す・外す段。

use crate::seq::Words;
use super::Effect;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use kome::ThreadId;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::{Hwnd, Role, User};

use crate::queue::KeyboardFocus;
use super::{API, Done, ISC_SHOWUIALL, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS, run};

/// スレッドのキーボードのフォーカス。
///
/// フォーカスを得るウィンドウには WM_IME_SETCONTEXT と WM_SETFOCUS が要るので、ウィンドウを入れられるのは、その段を作る
/// このファイルだけ (欄を外へ見せない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Focus(Option<Hwnd>);

impl Focus {
    /// フォーカスのあるウィンドウ。
    ///
    /// # 契約
    /// - 後: 持つウィンドウ。無ければ `None` @test(sake::guests childnest::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Option<Hwnd> {
        self.0
    }

    /// 段を送らずにフォーカスを外し (壊したウィンドウと、送り終えたウィンドウ)、持っていたウィンドウを返す。
    ///
    /// # 契約
    /// - 後: フォーカスは無い。返すのは前のウィンドウ @test(sake::guests childnest::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<Hwnd>)]
    pub const fn take(&mut self) -> Option<Hwnd> {
        self.0.take()
    }
}

impl KeyboardFocus for Focus {
    fn hwnd(self) -> Option<Hwnd> {
        self.0
    }

    fn leave(&mut self) {
        self.0 = None;
    }
}

/// フォーカスを `hwnd` へ移す段。
///
/// # 契約
/// - 拒む: 入力文脈を外したウィンドウへの別のウィンドウからの移動、またはキューを作れなければ `End`
/// - 後: 既にそのウィンドウなら何もしない。別のウィンドウにあれば、前のウィンドウへ WM_KILLFOCUS と WM_IME_SETCONTEXT (最後のエラーは、このアプリが前面なら WM_KILLFOCUS の前、他のアプリが前面なら後に 0 にする。guest/childnest.ja-golden・dlgspy.golden と childnest.golden・ctlpaint.golden)、次のウィンドウへ WM_IME_SETCONTEXT と、受け継いだ入力欄なら [`crate::derived::asked`] の問いと、WM_SETFOCUS を送る段 (Windows 実機 guest/childnest.golden の focus.inner)。無ければ焦点を移し、版 6 のクラスの問いにフォーカスを覚えさせ ([`crate::derived::Queries::focus`])、見えていれば入力文脈の状態の窓を開いたことにし ([`crate::Window::ime_status_open`])、最初のダイアログの準備を済ませ ([`crate::frame::MetricsOnce::focused`])、WM_IME_SETCONTEXT と WM_SETFOCUS (wParam は [`crate::input::Desktop::partner`]) を送る段。imm32 で入力文脈を外したウィンドウは、WM_IME_SETCONTEXT の後で最後のエラーを ERROR_INVALID_HANDLE にし、WM_SETFOCUS の後で 0 にする (Windows 実機 guest/showpopcap.golden: WM_SETFOCUS に入ったときの最後のエラーが 6、次の WM_WINDOWPOSCHANGED では 0) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    super::super::msg::ensure_queue_in(ctx, thread)?;
    // 借りた欄を読みながら同じ欄へ書くと Flux が止まるので、先に写す。
    let focused = super::super::msg::queue(ctx.dll_mut(), thread)?.focus.hwnd();
    match focused {
        Some(current) if current == hwnd => Ok(Vec::new()),
        Some(current) => {
            if ctx.dll().ime_detached(hwnd) || ctx.dll().ime_detached(current) {
                return Err(unsupported(API, User32Case::FocusDetached));
            }
            super::super::msg::queue(ctx.dll_mut(), thread)?.focus = Focus(Some(hwnd));
            // 同じスレッドの中の移りは入力文脈が同じなので、状態の窓は開いたまま新しいウィンドウへ移り、失う側は閉じる
            // 知らせを送らない (Windows 実機 guest/showactive.golden)。
            let windows = &mut ctx.dll_mut().windows;
            let open = windows.get_mut(current).is_some_and(|window| core::mem::take(&mut window.ime_status_open));
            if let Some(window) = windows.get_mut(hwnd) {
                window.ime_status_open = false;
            }
            let left = Step::Send(Send::values(current, Words { message: WM_KILLFOCUS, wparam: hwnd.0, lparam: 0 }));
            // 最後のエラーは、このアプリが前面なら WM_KILLFOCUS の前に、他のアプリが前面なら後に 0 になる。
            let [first, second] = if ctx.dll().desktop.activation.behind() { [left, Step::Succeed] } else { [Step::Succeed, left] };
            let mut steps = vec![
                first,
                second,
                Step::Send(Send::values(current, Words { message: WM_IME_SETCONTEXT, wparam: 0, lparam: ISC_SHOWUIALL })),
                Step::Send(Send::values(hwnd, Words { message: WM_IME_SETCONTEXT, wparam: 1, lparam: ISC_SHOWUIALL })),
            ];
            // 開いていた状態の窓は、得る側の WM_IME_SETCONTEXT の後で引き継ぐ (開いた知らせは送らない)。
            steps.extend(open.then_some(Step::Effect(Effect::StatusOpen(hwnd))));
            steps.extend(crate::derived::asked(ctx.dll(), hwnd));
            steps.push(Step::Send(Send::values(hwnd, Words { message: WM_SETFOCUS, wparam: current.0, lparam: 0 })));
            Ok(steps)
        }
        None => {
            let queue = super::super::msg::queue(ctx.dll_mut(), thread)?;
            queue.focus = Focus(Some(hwnd));
            queue.ime_started = true;
            let queries = &mut ctx.dll_mut().local.class_queries;
            *queries = queries.focus();
            ctx.dll_mut().local.metrics.focused();
            if let Some(window) = ctx.dll_mut().windows.get_mut(hwnd) {
                window.ime_status_open = window.visible();
            }
            let partner = ctx.dll().desktop.partner_word();
            let context = Step::Send(Send::values(hwnd, Words { message: WM_IME_SETCONTEXT, wparam: 1, lparam: ISC_SHOWUIALL }));
            let set_focus = Step::Send(Send::values(hwnd, Words { message: WM_SETFOCUS, wparam: partner, lparam: 0 }));
            if ctx.dll().ime_detached(hwnd) {
                return Ok(vec![context, Step::Error(WinError::INVALID_HANDLE), set_focus]);
            }
            Ok(vec![context, set_focus])
        }
    }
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
    let button = user.window(hwnd.0).is_some_and(|window| matches!(&window.role, Role::Control(control) if control.kind.presses()));
    if before.is_none() && button && !super::super::family::shown(user, hwnd) {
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
    let send = |message, wparam, lparam| Step::Send(Send::values(hwnd, Words { message, wparam, lparam }));
    let steps = vec![send(WM_KILLFOCUS, hwnd.0, 0), send(WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL), send(WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL), send(WM_SETFOCUS, hwnd.0, 0)];
    run(ctx, thread, steps, Done::Value(hwnd.0))
}

/// フォーカスを外す段 (新しいフォーカスはこのスレッドに無い)。
///
/// # 契約
/// - 後: 焦点があれば外し、WM_KILLFOCUS (wParam は [`crate::input::Desktop::partner`]) と WM_IME_SETCONTEXT を送る段。無ければ何もしない @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) fn unfocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    let partner = ctx.dll().desktop.partner_word();
    vec![Step::Send(Send::values(hwnd, Words { message: WM_KILLFOCUS, wparam: partner, lparam: 0 })), Step::Send(Send::values(hwnd, Words { message: WM_IME_SETCONTEXT, wparam: 0, lparam: ISC_SHOWUIALL }))]
}

/// フォーカスを外し (SetFocus(NULL))、前のフォーカスを答える。
///
/// フォーカスがあれば最後のエラーを 0 にして、そのウィンドウへ WM_KILLFOCUS (wParam 0) と WM_IME_SETCONTEXT (0) を送る。
/// 無ければ 0 を返すだけで、最後のエラーは変えない (Windows 実機 guest/nullfocus.golden)。活性のウィンドウは変えない。
///
/// # 契約
/// - 拒む: フォーカスがあって、このアプリが他のアプリの後ろにいるか、入力文脈を外したウィンドウなら `End`
/// - 後: 上の列を始め、前のフォーカス (無ければ 0) を返す @test(sake::guests nullfocus::the_default_host_matches_windows)
pub(crate) fn release(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    let Some(current) = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) else { return Ok(Reply::Return(0)) };
    if ctx.dll().desktop.activation.behind() {
        return Err(unsupported(API, User32Case::UnfocusBehind));
    }
    if ctx.dll().ime_detached(current) {
        return Err(unsupported(API, User32Case::FocusDetached));
    }
    super::super::msg::queue(ctx.dll_mut(), thread)?.focus = Focus(None);
    let left = Step::Send(Send::values(current, Words { message: WM_KILLFOCUS, wparam: 0, lparam: 0 }));
    let context = Step::Send(Send::values(current, Words { message: WM_IME_SETCONTEXT, wparam: 0, lparam: ISC_SHOWUIALL }));
    let steps = vec![Step::Succeed, left, context];
    run(ctx, thread, steps, Done::Value(current.0))
}

/// フォーカスを WM_KILLFOCUS を送らずに外す段。
///
/// # 契約
/// - 後: フォーカスがあれば外し、WM_IME_SETCONTEXT (0、ISC_SHOWUIALL) の段。無ければ何もしない @test(sake::guests showframed::the_default_host_matches_windows)
pub(super) fn drop_focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    vec![Step::Send(Send::values(hwnd, Words { message: WM_IME_SETCONTEXT, wparam: 0, lparam: ISC_SHOWUIALL }))]
}
