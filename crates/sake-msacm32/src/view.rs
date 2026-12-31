//! core の形の関数が借りる状態。

use sake_msacm32_core::calls::Naming;
use sake_msacm32_core::state::handles::Handles;
use sake_msacm32_core::describing::Described;
use sake_msacm32_core::driven::{Drive, View};
use sake_msacm32_core::visit::Visit;
use sake_save::Save;
use sake::end::End;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::win::error::WinError;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::{Msacm32, own};

/// 表だけを借りる。
pub(crate) fn handles<'a>(ctx: &'a mut Ctx<'_, '_, Msacm32>) -> &'a mut Handles {
    &mut ctx.dll_mut().handles
}

/// ハンドルを書き出す関数の借りる状態。
pub(crate) fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Msacm32>) -> Naming<'a> {
    let process = ctx.process();
    let (msacm32, _, env) = ctx.parts();
    Naming { guest: Guest::new(env, process), handles: &msacm32.handles }
}

/// ゲストのメモリと表を借りる。
pub(crate) fn driven<'a>(ctx: &'a mut Ctx<'_, '_, Msacm32>) -> View<'a> {
    let process = ctx.process();
    let (msacm32, _, env) = ctx.parts();
    View { guest: Guest::new(env, process), handles: &mut msacm32.handles }
}

/// 説明の関数の借りる状態。
pub(crate) fn described<'a>(ctx: &'a mut Ctx<'_, '_, Msacm32>) -> Described<'a> {
    let code_page = ctx.view().core.code_page;
    let View { guest, handles } = driven(ctx);
    Described { guest, handles, code_page, icon: super::needs::driver_icon() }
}

impl Carry<Msacm32> for Drive {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Msacm32>, _: Keep<N>) -> Result<Carried<core::convert::Infallible, N>, End> {
        own::drive(ctx, self.0).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<core::convert::Infallible, End> {
        Err(state("駆動部への仕事は関数へ戻らない"))
    }
}

impl Carry<Msacm32> for Visit {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Msacm32>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(match self {
            Visit::Quiet => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Carried::Now(0, keep)
            }
            Visit::Call { procedure, args } => {
                let args = args.into_iter().map(Arg::Pointer).collect();
                Carried::Later(Reply::Call(Callback { target: procedure, args, then: keep.then() }))
            }
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
