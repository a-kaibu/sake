//! メッセージの濾過: ChangeWindowMessageFilter。
//!
//! 整合性の低いプロセスから受け取ってよいメッセージの、プロセスごとの表を変える。sake のプロセスはどれも同じ整合性なので、
//! 表はメッセージの届き方を変えない。答えと最後のエラーは表で決まる (Windows 実機 guest/msgfilter.golden、808): 足す
//! (MSGFLT_ADD) は何度でも TRUE、除く (MSGFLT_REMOVE) は足してある間だけ TRUE で、除いた後の二度目は FALSE と
//! ERROR_INVALID_PARAMETER。0x10000 以上のメッセージと 0・3 の指定は FALSE と ERROR_INVALID_PARAMETER。TRUE の時は最後の
//! エラーを変えない。

use sake::win::api::Api;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::ask::filter::{View, change_window_message_filter, change_window_message_filter_ex};

use crate::User;
use crate::desktop::DESKTOP;
use crate::frame::FirstUse;

/// メッセージの濾過の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "ChangeWindowMessageFilter", narrow pure(filtering) change_window_message_filter, FirstUse::UNMEASURED),
    row!(User32, "ChangeWindowMessageFilterEx", pure(filtering) change_window_message_filter_ex),
];

fn filtering<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    View { windows: &user.windows, thread, desktop: Hwnd(DESKTOP), filter: &mut user.local.message_filter, guest: Guest::new(env, process) }
}
