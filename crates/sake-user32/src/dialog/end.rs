//! ダイアログを終える EndDialog の送りの列の運び方と、そのダイアログの状態。処理は [`sake_user32_core::dialog::end`]。

use sake_user32_core::answered::Expect;
use sake::win::step::MessageAnswer;
use crate::defproc::WM_ERASEBKGND;
use crate::input::WM_NCACTIVATE;
use crate::control::{Control, Kind};
use crate::Role;
use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Lresult;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::dialog::end::{Act, Ending, Sequence, Session};
use sake_user32_core::windows::Windows;

use crate::cases::User32Case;
use crate::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::seq::{Check, Done, Effect, Param, Send, Step, WindowPos, Words};
use crate::{Hwnd, User};
use sake_user32_core::dialog::state::Mode;
use super::{Modal, modal, modal_mut};

/// モーダルのダイアログ `hwnd` を、隠さず何も送らずに、値 `result` で終わったものにする。輪は次にメッセージを渡し終えたときに、
/// 見えるまま壊す (comctl32 のプロパティシートの輪は EndDialog を呼ばずに DestroyWindow する。Windows 実機 guest/sheetone.golden)。
///
/// # 契約
/// - 拒む: モーダルのダイアログでないか、プロパティシートでない持ち主のあるダイアログなら `End`
/// - 後: 値を覚えて TRUE @test(sake::guests sheetone::the_default_host_matches_windows)
pub(crate) fn finish_dialog(ctx: &mut Ctx<'_, '_, User>, (hwnd, result): (Hwnd, Lresult)) -> Result<Reply, End> {
    const API: &str = "FinishDialog";
    if modal(ctx.dll(), hwnd).is_none_or(|modal| modal.owner.is_some() && modal.mode != Mode::Sheet) {
        return Err(unsupported(API, User32Case::EndNonDialog));
    }
    let modal = modal_mut(ctx.dll_mut(), hwnd)?;
    *modal = modal.ended_with(MessageAnswer::short(result.0));
    Ok(Reply::Return(TRUE))
}

/// comctl32 のプロパティシートの手続きが、持ち主のあるモーダルのダイアログをシートにする。
///
/// # 契約
/// - 拒む: モーダルのダイアログでなければ `End`
/// - 後: 持ち主へ WM_ENTERIDLE を送らず、終わるときに持ち主へ活性を返してから動かすダイアログにして TRUE @test(sake::guests sheetowned::the_default_host_matches_windows)
pub(crate) fn sheet_dialog(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    modal_mut(ctx.dll_mut(), hwnd)?.mode = Mode::Sheet;
    Ok(Reply::Return(TRUE))
}

impl Session for User {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn modal_mut(&mut self, hwnd: Hwnd) -> Option<&mut Modal> {
        modal(self, hwnd)?;
        modal_mut(self, hwnd).ok()
    }

    fn active(&self) -> Option<Hwnd> {
        self.desktop.activation.active()
    }

    fn behind(&self) -> bool {
        self.desktop.activation.behind()
    }

    fn front_first(&self) -> &[Hwnd] {
        self.desktop.stack.front_first()
    }

    fn holds_focus(&self, hwnd: Hwnd) -> bool {
        crate::family::holds_focus(self, hwnd)
    }

    fn push_default(&self, hwnd: Hwnd) -> Option<bool> {
        match self.window(hwnd.0).map(|_| self.roles.of(hwnd)) {
            Some(Role::Control(Control { kind: Kind::PushButton { default, .. }, .. })) => Some(*default),
            Some(Role::Control(_) | Role::Derived(_) | Role::Guest | Role::Dialog(_) | Role::Screen) | None => None,
        }
    }
}

/// EndDialog の借りる状態。
pub(super) fn ending<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Ending<'a> {
    let code_page = ctx.core().code_page;
    let (user, _, _, _) = ctx.layers();
    Ending { session: user, code_page }
}

/// 一段を送りの列の段にする。
pub(super) fn step(act: Act) -> Step {
    let send = |hwnd, message, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    match act {
        Act::Undisable(hwnd) => Step::Effect(Effect::Disabled { hwnd, disabled: false }),
        Act::Send { hwnd, message, wparam, lparam } => Step::Send(Send::values(hwnd, Words { message, wparam, lparam })),
        Act::Focus(hwnd) => Step::Focus(hwnd),
        Act::Changing { hwnd, after, flags } => send(hwnd, WM_WINDOWPOSCHANGING, Param::Pos(WindowPos { hwnd, after, rect: [0; 4], flags })),
        Act::Changed { hwnd, flags } => send(hwnd, WM_WINDOWPOSCHANGED, Param::Placed { hwnd, after: 0, flags }),
        Act::Hide(hwnd) => Step::Effect(Effect::Hide(hwnd)),
        Act::Succeed => Step::Succeed,
        Act::Error(error) => Step::Error(error),
        Act::Activate(hwnd) => Step::Effect(Effect::Activate(hwnd)),
        Act::Raise(hwnd) => Step::Effect(Effect::Raise(hwnd)),
        Act::Retire(hwnd) => Step::Effect(Effect::Retire(hwnd)),
        Act::Ask { hwnd, message, wparam, lparam } => Step::Send(Send { hwnd, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Answer }),
        Act::AskKey { hwnd, key } => Step::Send(Send { hwnd, message: sake_user32_core::dialog::keyboard::WM_GETDLGCODE, wparam: Param::Value(key.wparam()), lparam: Param::Msg(key), check: Check::Answer }),
        Act::Follow(follow) => Step::Dialog { act: super::message::Keyed::Follow(follow), answer: 0 },
        Act::Translate(message) => Step::Dialog { act: super::message::Keyed::Translate(message), answer: 0 },
        Act::Blink(hwnd) => Step::Dialog { act: super::message::Keyed::Blink(hwnd), answer: 0 },
        Act::Erase(hwnd) => Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }),
        Act::Present(hwnd) => Step::Effect(Effect::Present(hwnd)),
        Act::ShowFamily(hwnd) => Step::Effect(Effect::ShowFamily(hwnd)),
        Act::Expose(hwnd) => Step::Effect(Effect::Expose(hwnd)),
        Act::Flush(hwnd) => Step::Paint(hwnd),
        Act::Unfocus => Step::Unfocus,
        Act::Disable(hwnd) => Step::Effect(Effect::Disabled { hwnd, disabled: true }),
        Act::Default { hwnd, default } => Step::Effect(Effect::Default { hwnd, default }),
        Act::Invalidate(hwnd) => Step::Effect(Effect::Invalidate(hwnd)),
        Act::Yield { from, to } => Step::Send(Send { hwnd: from, message: WM_NCACTIVATE, wparam: Param::Value(0), lparam: Param::Value(to.0), check: Check::Expect(Expect::Activation) }),
    }
}

impl Carry<User> for Sequence {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        // 列は終われば戻り値を返して終わるので、続きは積まない。
        let thread = ctx.thread();
        crate::seq::run(ctx, thread, self.acts.into_iter().map(step).collect(), Done::Value(self.value)).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(sake::win::state("列の終わりを待つ続きは無い"))
    }
}
