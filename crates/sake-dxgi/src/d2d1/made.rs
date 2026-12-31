//! ブラシ、レイヤー、ジオメトリ、線の形を作る方法が借りる状態と、物の区画を作る頼みの運び方。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_winapi::invoke::Invoke;
use sake_d2d1_core::made::{Blocking, Building, Factories, Kept, Keeping, Maker, Resources, Shape, Shaper};
use sake_save::Save;
use sake_d2d1_core::lists::List;

use super::bitmap::Bitmap;
use sake_vector::real::Real;
use super::D2d1;
use super::brush::radial::RadialBrush;
use super::brush::{Linear, Solid, Stops};
use super::factory::DPI;
use super::form::Format;
use super::target::{Place, Target};
use super::figure::Outline;
use super::object::{Body, Group, Object, Thing, create};
use super::path::Path;

impl Resources for D2d1 {
    fn target_device(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(device, Thing::Target(_))) => Some(*device),
            _ => None,
        }
    }

    fn bitmap_device(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(device, Thing::Bitmap(_) | Thing::Shared(_))) => Some(*device),
            _ => None,
        }
    }

    fn device_factory(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Device(device)) => Some(device.factory),
            _ => None,
        }
    }

    fn target_dots(&self, at: u32) -> Option<[Real; 2]> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Target(target))) => Some(target.dots),
            _ => None,
        }
    }

    fn collection(&self, at: u32) -> bool {
        matches!(self.objects.kind_ref(at), Some(Object::Owned(_, Thing::Stops(_))))
    }
}

/// 値から、装置 `device` の物か、道の口を組む。
fn object(device: u32, kept: Kept) -> Object {
    let thing = match kept {
        Kept::Sink(path) => return Object::Sink(path),
        Kept::Solid { look, color } => Thing::Solid(Solid { look, color }),
        Kept::Linear { look, start, end, stops } => Thing::Linear(Linear { look, start, end, stops }),
        Kept::Radial { look, center, offset, radius, stops } => Thing::Radial(RadialBrush { look, center, offset, radius, stops }),
        Kept::Bitmap(brush) => Thing::BitmapBrush(brush),
        Kept::Pixels { image, dots, options } => Thing::Bitmap(Bitmap { options, ..Bitmap::plain(image, dots) }),
        Kept::Layer(size) => Thing::Layer(size),
        Kept::List => Thing::List(List::default()),
        Kept::Effect(effect) => Thing::Effect(effect),
        Kept::Stops { stops, made, extend } => Thing::Stops(Stops { stops, made, extend }),
        Kept::Context { factory } => {
            Thing::Target(Box::new(Target::new(factory, Place::Context, ([0, 0], Format { code: 0, alpha: 0 }), [DPI; 2])))
        }
    };
    Object::Owned(device, thing)
}

impl Carry<D2d1> for Keeping {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = create(ctx, "ID2D1RenderTarget", object(self.device, self.kept))?;
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("物を作る頼みは後から届かない"))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Maker)]
pub(super) fn maker<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Maker<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Maker { resources: dll, guest: Guest::new(env, process) }
}

impl Factories for D2d1 {
    fn is_factory(&self, at: u32) -> bool {
        matches!(self.objects.kind_ref(at), Some(Object::Factory))
    }

    fn geometry_factory(&self, at: u32) -> Option<u32> {
        match self.objects.kind_ref(at) {
            Some(Object::Made(factory, body)) if body.is_geometry() => Some(*factory),
            _ => None,
        }
    }
}

/// 値から工場の物を組む。
fn body(shape: Shape) -> Body {
    match shape {
        Shape::Rectangle(values) => Body::Rectangle(values),
        Shape::Rounded(values) => Body::Rounded(values),
        Shape::Ellipse(values) => Body::Ellipse(values),
        Shape::Group { mode, sources } => Body::Group(Group { mode, sources }),
        Shape::Transformed(source, matrix) => Body::Transformed(source, matrix),
        Shape::Path => Body::Path(Path::New, Outline::empty()),
        Shape::Stroke(stroke) => Body::Stroke(stroke),
        Shape::Block(state, params) => Body::Block(state, params),
    }
}

impl Carry<D2d1> for Building {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = create(ctx, "ID2D1Factory", Object::Made(self.factory, body(self.shape)))?;
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("物を作る頼みは後から届かない"))
    }
}

impl Carry<D2d1> for Blocking {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        match self {
            Blocking::Build(building) => building.carry(ctx, keep),
            Blocking::Call(invoke) => Ok(match invoke.carry(ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(returned.value, keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        Ok(<Invoke as Carry<D2d1>>::received(arrived)?.value)
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Shaper)]
pub(super) fn shaper<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Shaper<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Shaper { factories: dll, guest: Guest::new(env, process) }
}
