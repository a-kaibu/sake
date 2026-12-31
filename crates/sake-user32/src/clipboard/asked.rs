//! [`sake_user32_core::clipask`] に貸す状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest as Caller;
use core::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::clipask::{Opening, ListView, ListenerView, NameView, View};
use sake_user32_core::clipboard::Process;
use sake_user32_core::clipcalls::{Block, Clip, ClipAsk, ClipReply};
use sake_user32_core::stray::Strays;

use crate::User;

pub(super) fn board<'a>(ctx: &'a Ctx<'_, '_, User>) -> View<'a> {
    View { board: &ctx.dll().clipboard, thread: ctx.thread() }
}

pub(super) fn list<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> ListView<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    ListView { board: &user.clipboard, guest: Caller::new(env, process) }
}

pub(super) fn names<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> NameView<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    NameView { atoms: &user.atoms, guest: Caller::new(env, process) }
}

/// `OpenClipboard` の借りる状態。
pub(super) fn opening<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Opening<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    Opening { board: &mut user.clipboard, windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows }, thread }
}

pub(super) fn listeners<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> ListenerView<'a> {
    let user = ctx.dll_mut();
    ListenerView {
        board: &mut user.clipboard,
        windows: &user.windows,
        strays: Strays { combo: &user.inherited, ime: &user.ime_windows },
    }
}

/// クリップボードの操作の借りる状態。
pub(super) fn clip<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Clip<'a> {
    let (thread, process, machine, caller) = (ctx.thread(), Process(ctx.core().pid), ctx.core().code_page, ctx.process());
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Clip { board: &mut user.clipboard, windows: &user.windows, strays, thread, process, machine, guest: Caller::new(env, caller) }
}

impl Carry<User> for ClipAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<ClipReply, N>, End> {
        let api = keep.api();
        let reply = match self {
            ClipAsk::Send { to, message, wparam, lparam } => {
                let window = ctx.dll().window(to.0).ok_or(sake::win::state("クリップボードの窓が無い"))?;
                let args = crate::api::procedure_args(to, message, Arg::Value(wparam), Arg::Value(lparam));
                return Ok(Carried::Later(Reply::Call(Callback { target: window.proc_addr, args, then: keep.then() })));
            }
            ClipAsk::Post(notice) => {
                super::post_updates(ctx, &notice)?;
                ClipReply::Done
            }
            ClipAsk::Free { handle } => {
                crate::needs::free_global(ctx, api, handle)?;
                ClipReply::Done
            }
            ClipAsk::Read { handle } => {
                let (at, bytes) = crate::needs::global_bytes(ctx, api, handle)?;
                ClipReply::Block(Block { at, bytes })
            }
            ClipAsk::Moveable { handle } => ClipReply::Moveable(crate::needs::global_moveable(ctx, api, handle)?),
            ClipAsk::Make { bytes } => match crate::needs::alloc_global(ctx, api, bytes.len())? {
                Some((handle, at)) => {
                    let process = ctx.process();
                    let (_, _, _, env) = ctx.layers();
                    sake::win::step::Guest::new(env, process).write(Va::new(at), &bytes).map_err(|_| sake::win::state("Global のブロックへ書けない"))?;
                    ClipReply::Made(Some(handle))
                }
                None => ClipReply::Made(None),
            },
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<ClipReply, End> {
        arrived.result().map(ClipReply::Value)
    }
}
