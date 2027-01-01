//! 工場の頼む物を作る。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_windowscodecs_core::factory::bitmaps as creating;
use sake_windowscodecs_core::factory::section;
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
            Kind::ColorContext => Object::ColorContext(sake_windowscodecs_core::color::ColorContext::default()),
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

/// ビットマップを作る行が借りる状態。
pub(crate) fn bitmaps<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> creating::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    let Windowscodecs { objects, listed, .. } = windowscodecs;
    creating::State { objects, listed, component: crate::info::component, guest: Guest::new(env, process) }
}

impl Carry<Windowscodecs> for creating::Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        let reply = match self {
            Self::Zeroed(size) => ctx.heap_alloc_zeroed(size)?,
            Self::Loaded => {
                crate::loads::bitmap(ctx)?;
                Some(0)
            }
            Self::Object(object) => Some(made(ctx, *object)?),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        Err(state("ビットマップを作る頼みは後から届かない"))
    }
}

impl Carry<Windowscodecs> for section::Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<section::Supplied, N>, End> {
        let supplied = match self {
            Self::Map { section, low, len } => section::Supplied::Mapped(crate::needs::map(ctx, "WICCreateBitmapFromSection", section, low, len)?),
            Self::Object(object) => section::Supplied::Made(made(ctx, *object)?),
        };
        Ok(Carried::Now(supplied, keep))
    }

    fn received(_: Arrived<'_>) -> Result<section::Supplied, End> {
        Err(state("共有メモリのビットマップの頼みは後から届かない"))
    }
}
