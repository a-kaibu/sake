//! ブラシとレイヤーを作る方法が借りる状態と、物の区画を作る頼みの運び方。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d2d1_core::made::{Kept, Keeping, Maker, Resources};
use sake_save::Save;

use super::D2d1;
use super::brush::radial::RadialBrush;
use super::brush::{Linear, Solid};
use super::object::{Object, Thing, create};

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

    fn collection(&self, at: u32) -> bool {
        matches!(self.objects.kind_ref(at), Some(Object::Owned(_, Thing::Stops(_))))
    }
}

/// 値から装置の物を組む。
const fn thing(kept: Kept) -> Thing {
    match kept {
        Kept::Solid { look, color } => Thing::Solid(Solid { look, color }),
        Kept::Linear { look, start, end, stops } => Thing::Linear(Linear { look, start, end, stops }),
        Kept::Radial { look, center, offset, radius, stops } => Thing::Radial(RadialBrush { look, center, offset, radius, stops }),
        Kept::Bitmap(brush) => Thing::BitmapBrush(brush),
        Kept::Layer(size) => Thing::Layer(size),
    }
}

impl Carry<D2d1> for Keeping {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = create(ctx, "ID2D1RenderTarget", Object::Owned(self.device, thing(self.kept)))?;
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
