//! Present の頼み ([`sake_d3d9_core::d3d8::present`]) の運び方。窓の画素は user32 の持ち物。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::d3d8::present::{Paint, Presenter, Window, stretch};
use sake_save::Save;

use super::D3d8;
use super::needs::{draw, show};
use super::object::Kind;

/// Present の借りる状態。
pub(super) fn presenter<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Presenter<'a, Kind> {
    let process = ctx.process();
    let (d3d, desk, _, env) = ctx.layers();
    Presenter { objects: &mut d3d.objects, full: &mut d3d.full, windows: &desk.user.windows, guest: Guest::new(env, process) }
}

impl Carry<D3d8> for Paint {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Paint::Whole { window, pixels } => show(ctx, window.0, pixels)?,
            Paint::Part { window, pixels, surface, across, down, width } => draw(ctx, window.0, |canvas| stretch(&pixels, surface, (across, down), Window { pixels: canvas, width }))?,
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む出す頼みに、後からの知らせが届いた"))
    }
}
