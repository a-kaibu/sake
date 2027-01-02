//! ウィンドウのフック: SetWindowsHookExA・W・CallNextHookEx・UnhookWindowsHookEx と、WH_GETMESSAGE と WH_CALLWNDPROC の呼び出し。
//!
//! Windows 実機 (guest/hookown.golden): 後に掛けたフックから呼び、次を呼ぶかは関数が CallNextHookEx で決める。WH_GETMESSAGE は、
//! 取り出したメッセージ (残して見るものも) をゲストの MSG に書いた後で呼び、wParam は取り除くなら 1。関数の書き換えた MSG が
//! GetMessage と PeekMessage の答えになる。

use core::fmt::Debug;

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::callback::{Arg, Callback, Observed, Then};
use sake::win::ctx::Ctx;
use sake::win::portable::MsgAt;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::hooks::{CallHook, CallNextHook, Hooking, Kind, set_windows_hook_ex, unhook_windows_hook_ex};

use crate::then::UserThen;
use crate::{Message, User};

pub(crate) use sake_user32_core::hooks::Hooks;

/// フックの関数の表。
pub static APIS: [Api; 4] = [
    api!(User32, "SetWindowsHookExA", pure(hooking) set_windows_hook_ex),
    api!(User32, "SetWindowsHookExW", pure(hooking) set_windows_hook_ex),
    api!(User32, "UnhookWindowsHookEx", pure(hooking) unhook_windows_hook_ex),
    api!(User32, "CallNextHookEx", step(hooking) CallNextHook),
];

/// フックの関数の借りる状態。
fn hooking<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Hooking<'a> {
    let thread = ctx.thread();
    let (user, _, core, _) = ctx.layers();
    let foreign = user.queues.any_thread(|queued| core.teb_of(queued).is_none());
    Hooking { hooks: &mut user.local.hooks, ids: core, foreign, thread }
}

impl Carry<User> for CallHook {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let args = vec![Arg::Value(self.code), Arg::Exact(self.wparam), Arg::Exact(self.lparam)];
        Ok(Carried::Later(Reply::Call(Callback { target: self.function, args: args.into(), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result().map_err(|_| state("フックの戻りでない知らせが届いた"))
    }
}

/// 取り出して MSG に書いたメッセージの、返し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Taken {
    /// ゲストの MSG の番地。
    pub msg: MsgAt,
    /// GetMessage か。
    pub get: bool,
    /// 取り除いたか。
    pub removed: bool,
}

/// 取り出して書いたメッセージ `message` を、フックがあれば見せてから返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後に掛けたフックを、code 0、wParam は取り除くなら 1、lParam は MSG で呼ぶ。無ければ返す @test(sake::guests hookown::the_default_host_matches_windows)
pub(crate) fn fetched(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, taken: Taken, message: Message) -> Result<Reply, End> {
    match ctx.dll().local.hooks.latest((thread, Kind::Fetched), None) {
        Some(found @ (_, hook)) => {
            ctx.dll_mut().local.hooks.enter(thread, found);
            let args = vec![Arg::Value(0), Arg::Value(u32::from(taken.removed)), Arg::Value(taken.msg.at().get())];
            Ok(Reply::Call(Callback { target: hook.function, args: args.into(), then: UserThen::Hook(taken).then() }))
        }
        None => crate::retrieve::taken(ctx, message.message, taken.get, taken.removed),
    }
}

/// 取り出しのフックの関数が戻った。
///
/// # 契約
/// - 拒む: MSG を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書き換えた後の MSG で返す @test(sake::guests hookown::the_default_host_matches_windows)
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, taken: Taken) -> Result<Reply, End> {
    ctx.dll_mut().local.hooks.leave(thread);
    match crate::msg::read_msg(ctx, taken.msg)? {
        Ok(message) => crate::retrieve::taken(ctx, message.message, taken.get, taken.removed),
        Err(reply) => Ok(reply),
    }
}

/// 送るメッセージの続き `then`。呼んだスレッドに WH_CALLWNDPROC のフックがあれば、手続きの前にフックへ見せる。
///
/// フックの受ける nCode と wParam は 0 (Windows 実機 guest/callsend.golden)。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests callsend::the_default_host_matches_windows)
pub(crate) fn watched(ctx: &mut Ctx<'_, '_, User>, then: Then) -> Then {
    let thread = ctx.thread();
    let Some(found @ (_, hook)) = ctx.dll().local.hooks.latest((thread, Kind::Sent), None) else { return then };
    ctx.dll_mut().local.hooks.enter(thread, found);
    Then::Observed(Box::new(Observed { observer: hook.function, leave: UserThen::Watched.then(), then }))
}

/// 手続きの前のフックが戻った。
pub(crate) fn seen(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Reply {
    ctx.dll_mut().local.hooks.leave(thread);
    Reply::Return(0)
}
