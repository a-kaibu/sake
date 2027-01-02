//! 描く一枚の方法の、ホストへの頼み。方法は [`sake_d2d1_core::frames`]。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d2d1_core::frames::{Drawn, Frames, Framing, Snapshot};
use sake_save::Save;
use sake_vector::image::Image;
use sake_winapi::invoke::{Invoke, Returned};

use super::D2d1;
use super::object::{Object, Thing};

/// 溜めた命令と画素の扱いで出る誤りの方法の名前。
const API: &str = "ID2D1RenderTarget";

impl Frames for D2d1 {
    fn picture(&mut self, bitmap: u32) -> Option<&mut Image> {
        let Some(Object::Owned(_, Thing::Bitmap(bitmap))) = self.objects.kind_mut(bitmap) else { return None };
        self.shelf.image_mut(&mut bitmap.image)
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Framing)]
pub(super) fn framing<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Framing<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Framing { frames: dll, guest: Guest::new(env, process) }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Snapshot)]
pub(super) fn snapshot<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Snapshot<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Snapshot { objects: dll, guest: Guest::new(env, process) }
}

impl Carry<D2d1> for Drawn {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        match self {
            Self::Settle(target) => super::draw::settle(ctx, API, target)?,
            Self::Close(target) => super::layer::close(ctx, API, target)?,
            Self::GiveBack { target, kept } => super::layer::give_back(ctx, API, target, kept)?,
            Self::Present(target) => super::present::present(ctx, API, target)?,
            Self::Load(target) => super::dc::load(ctx, API, target)?,
            Self::Call(invoke) => return invoke.carry(ctx, keep),
        }
        Ok(Carried::Now(Returned { value: 0, blocks: Vec::new() }, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D2d1>>::received(arrived)
    }
}
