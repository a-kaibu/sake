//! 工場の頼む物を作る。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_windowscodecs_core::factory::calls::{Factories, Kind, NewObject, State};

use super::*;

/// 表の行が借りる状態。
pub(super) fn factories<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    State { factories: windowscodecs, guest: Guest::new(env, process) }
}

impl Factories for Windowscodecs {
    fn is_factory(&self, at: u32) -> bool {
        matches!(self.objects.kind_ref(at), Some(Object::Factory))
    }
}

impl Carry<Windowscodecs> for NewObject {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let object = match self.kind {
            Kind::Palette => Object::Palette(sake_image::Palette::default()),
            Kind::Converter => Object::Converter(Converter::New),
            Kind::Scaler => Object::Scaler(super::super::scaler::State::New),
            Kind::Clipper => Object::Clipper(None),
            Kind::Turner => Object::Turner(Turning::New),
            Kind::Stream => Object::Stream(flow::opened_flow(ctx.dll_mut(), Flow::New)?),
        };
        Ok(Carried::Now(made(ctx, object)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("物を作る頼みは後から届かない"))
    }
}
