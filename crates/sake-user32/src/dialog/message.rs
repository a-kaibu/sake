//! IsDialogMessageA・W の表の行と、その処理の借りる状態。処理は [`sake_user32_core::dialog::press`] と [`sake_user32_core::dialog::navigate`]。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::halted;
use sake_user32_core::dialog::navigate::{self, Follow, Keyboard};
use sake_user32_core::dialog::press::{IsDialogMessageA, IsDialogMessageW, Pressing};
use sake_input_core::key::Vk;

use crate::seq::Step;
use crate::{Hwnd, Message, User};

/// ダイアログのメッセージの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "IsDialogMessageA", step(pressing) IsDialogMessageA),
    row!(User32, "IsDialogMessageW", step(pressing) IsDialogMessageW),
];

/// 続きの段を作るときに止めた名前。
const API: &str = "IsDialogMessageA";

impl Keyboard for User {
    fn focus(&self, thread: ThreadId) -> Option<Hwnd> {
        self.queues.get(&thread).and_then(|queue| queue.focus.hwnd())
    }

    fn down(&self, thread: ThreadId, vk: Vk) -> bool {
        self.queues.get(&thread).is_some_and(|queue| queue.keys.down(vk))
    }

    fn plain_edit(&self, hwnd: Hwnd) -> bool {
        self.window(hwnd.0).is_some_and(|window| matches!(self.roles.of(hwnd), crate::Role::Control(control) if crate::control::kind::plain_edit(&control.kind, sake_user32_core::template::Styles { style: window.style, ex_style: window.ex_style })))
    }

    fn blinks(&self, message: &Message) -> bool {
        let words = (sake_user32_core::message::narrow(message.wparam), sake_user32_core::message::narrow(message.lparam));
        matches!(words, (Ok(wparam), Ok(lparam)) if crate::control::caret::blinks(message.message, wparam, lparam))
    }
}

/// IsDialogMessage の借りる状態。
fn pressing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Pressing<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    Pressing { guest: sake::win::step::Guest::new(env, process), thread, keyboard: user }
}

/// 送ったメッセージの答え `answer` を見て、続きの段を決める。
///
/// # 契約
/// - 拒む: [`navigate::act`] の拒むもの
/// - 後: 続きの段 @test(sake::guests dlgspy::the_default_host_matches_windows)
pub(crate) fn followed(ctx: &mut Ctx<'_, '_, User>, follow: Follow, answer: u32) -> Result<Vec<Step>, End> {
    let thread = ctx.thread();
    match navigate::act(ctx.dll_mut(), thread, follow, answer) {
        Ok(acts) => Ok(acts.into_iter().map(super::end::step).collect()),
        Err(halt) => match halted(API, ctx.at(), halt) {
            Err(end) => Err(end),
            Ok(_) => Err(state("続きの段を決めるときに番地に触れた")),
        },
    }
}

