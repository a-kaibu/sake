//! IWICStream の読み書きの頼みの運び方。流れを動かすのは [`crate::flow`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_windowscodecs_core::stream::io::{State, Supplied, Wanted};

use crate::Windowscodecs;
use crate::flow::{self, Tap};
use crate::objects::Halt;

/// 読み書きの方法の行が借りる状態。
pub(super) fn transferring<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    State { flows: windowscodecs, guest: Guest::new(env, process) }
}

/// 流れを読み書きする方法の名前と、流れの番地。
const fn named(wanted: Wanted) -> (&'static str, u32) {
    match wanted {
        Wanted::Pull { this, .. } => ("IWICStream::Read", this),
        Wanted::Push { this, .. } => ("IWICStream::Write", this),
        Wanted::Go { this, .. } | Wanted::Outer { this } => ("IWICStream::Seek", this),
        Wanted::Extent { this } => ("IWICStream::Stat", this),
    }
}

fn supplied(ctx: &mut Ctx<'_, '_, Windowscodecs>, wanted: Wanted) -> Result<Supplied, Halt> {
    let (api, this) = named(wanted);
    let tap = Tap::Inner(flow::stream_number(ctx, api, this)?);
    Ok(match wanted {
        Wanted::Pull { count, .. } => Supplied::Pulled(flow::pull(ctx, api, tap, count)?),
        Wanted::Push { from, count, .. } => Supplied::Pushed(flow::push(ctx, api, tap, from, count)?),
        Wanted::Go { origin, by, .. } => Supplied::Went(match flow::go(ctx, api, tap, origin, by) {
            Ok(at) => Ok(at),
            Err(Halt::Answer(Reply::Return(code))) => Err(code),
            Err(halt) => return Err(halt),
        }),
        Wanted::Outer { .. } => Supplied::Outer(flow::outer_position(ctx, api, tap)?),
        Wanted::Extent { .. } => {
            let (size, times) = flow::extent(ctx, api, tap)?;
            Supplied::Extent(size, times)
        }
    })
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match supplied(ctx, self) {
            Ok(done) => Ok(Carried::Now(done, keep)),
            Err(Halt::Answer(reply)) => Ok(Carried::Later(reply)),
            Err(Halt::End(end)) => Err(end),
        }
    }

    fn received(_: Arrived<'_>) -> Result<Supplied, End> {
        Err(state("流れの読み書きは後から届かない"))
    }
}
