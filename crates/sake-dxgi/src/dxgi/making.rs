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
use sake_save::Save;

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
