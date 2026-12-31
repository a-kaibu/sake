//! 面を見せる頼み ([`Making`]) の運び方。その場で済む。

use sake_d3d11_core::object::binding::{Reserving, Sealing};
use super::object::let_go;
use sake_d3d11_core::object::creating::Building;
use super::needs;
use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d11_core::object::making::{Making, Which};
use sake_d3d11_core::object::watching::{EVENT, NOTHING, Notice, OTHER};
use sake::win::args::Hwnd;
use sake::win::handles::Handle;
use super::needs::Named;
use sake_d3d11_core::object::locking::{Held, Hold};
use sake_d3d11_core::object::factory::Marking;
use sake_winapi::wait::{Signals, Wait};
use sake::win::kernel32::wait::deadline_after;
use kome::{SignalMode, SignalOp, SignalSpec, WaitMode};
use sake_save::Save;
use sake_d3d11_core::object::sharing::nt::{Named as Found, Naming, Publishing};
use sake_kernel32_core::sync::shares::{Published, named, publish};
use sake::win::kernel32::Kernel32;

use super::Dxgi;
use super::object::{face, place};

impl Carry<Dxgi> for Making {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let id = match self.which {
            Which::Known(id) => id,
            Which::New { kind, parents, held } => place(ctx.dll_mut(), *kind, parents, held)?,
        };
        ctx.dll_mut().retain(id)?;
        let mut address = face(ctx, id, self.face)?;
        if let Some(then) = self.then {
            address = face(ctx, id, then)?;
        }
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("面を見せる頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Building {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        match self {
            Building::Reserve(len) => {
                let base = needs::allocate_surface(ctx, len)?;
                Ok(Carried::Now(match base { Some(base) => base.get(), None => 0 }, keep))
            }
            Building::Show(making) => making.carry(ctx, keep),
        }
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("資源を作る頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Reserving {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Building::Reserve(self.0).carry(ctx, keep)
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("区画を取る頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Sealing {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        match self {
            Sealing::Free(regions) => {
                regions.into_iter().try_for_each(|region| ctx.free_pages(region))?;
                Ok(Carried::Now(0, keep))
            }
            Sealing::Show(making) => making.carry(ctx, keep),
            Sealing::Drop(dropped) => {
                dropped.into_iter().try_for_each(|id| let_go(ctx, id))?;
                Ok(Carried::Now(0, keep))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("列を閉じる頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Notice {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let answer = match self {
            Notice::Window(window) => u32::from(needs::window_face(ctx, Hwnd(window)).is_some()),
            Notice::Named(handle) => match needs::named(ctx, Handle(handle)) {
                Named::Event(_) => EVENT,
                Named::Other => OTHER,
                Named::Nothing => NOTHING,
            },
            Notice::Post { window, message } => {
                needs::post_to_window(ctx, Hwnd(window), message)?;
                0
            }
            Notice::Raise(handle) => {
                let Named::Event(object) = needs::named(ctx, Handle(handle)) else { return Err(state("立てるイベントが無い")) };
                needs::raise(ctx, object)?;
                0
            }
        };
        Ok(Carried::Now(answer, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("窓とイベントへの頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Marking {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        match self {
            Marking::Mark => {
                ctx.mark(sake::win::companions::Deed::Factory);
                Ok(Carried::Now(0, keep))
            }
            Marking::Show(making) => making.carry(ctx, keep),
        }
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("工場を作る頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Hold {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<Held, N>, End> {
        let answer = match self {
            Hold::Create => {
                let process = ctx.process();
                Held::Made(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1))?)
            }
            Hold::Park { signal, millis } => {
                let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
                let wait = Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline, alertable: false };
                return Ok(match Carry::<Dxgi>::carry(wait, ctx, keep)? {
                    Carried::Now(woken, keep) => Carried::Now(Held::Woken(woken), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Hold::Set(signal) => {
                let process = ctx.process();
                ctx.env().kernel.signal(process, signal, SignalOp::Set(1))?;
                Held::Done
            }
            Hold::Release(signal) => {
                let process = ctx.process();
                ctx.env().kernel.release_object(process, signal)?;
                Held::Done
            }
            Hold::Drop(dropped) => {
                dropped.into_iter().try_for_each(|id| let_go(ctx, id))?;
                Held::Done
            }
        };
        Ok(Carried::Now(answer, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Held, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Woken(woken) => Ok(Held::Woken(woken)),
            Arrived::Returned(..) => Err(state("錠の待ちの続きに、手続きの戻りが届いた")),
        }
    }
}

impl Carry<Dxgi> for Publishing {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<Published, N>, End> {
        let mut kernel = ctx.base::<Kernel32>();
        let (dll, core, _) = kernel.parts();
        let made = publish(&mut core.handles, &mut dll.objects, self.0).map_err(state)?;
        Ok(Carried::Now(made, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Published, End> {
        Err(state("共有のハンドルを作る頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Naming {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<Found, N>, End> {
        Ok(match self {
            Naming::Find(name) => Carried::Now(Found::Key(named(&ctx.base::<Kernel32>().dll().objects, &name)), keep),
            Naming::Show(making) => match making.carry(ctx, keep)? {
                Carried::Now(address, keep) => Carried::Now(Found::Face(address), keep),
                Carried::Later(reply) => Carried::Later(reply),
            },
        })
    }

    fn received(_: Arrived<'_>) -> Result<Found, End> {
        Err(state("名前で開く頼みは後から届かない"))
    }
}
