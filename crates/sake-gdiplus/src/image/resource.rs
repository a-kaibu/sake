//! `GdipCreateBitmapFromResource`。処理は [`sake_gdiplus_core::image::from_resource`]。資源の在りかは user32 と同じに引く。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdiplus_core::image::from_resource::{CreateFromResource, Found, ResourceAsk, ResourceReply};
use sake_save::Save;
use sake_user32::bitmap::{BitmapResource, bitmap_resource};
use sake_winapi::alloc::Allocate;

use crate::Gdiplus;
use crate::image::view;

/// 資源から絵を作る関数。
pub static APIS: [Api; 1] = [
    api!(Gdiplus, "GdipCreateBitmapFromResource", narrow step(view) CreateFromResource),
];

impl Carry<Gdiplus> for ResourceAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<ResourceReply, N>, End> {
        match self {
            ResourceAsk::Find { module, key } => {
                let found = match bitmap_resource(ctx.core(), keep.api(), module, &key)? {
                    BitmapResource::At(at) => Found::At(at),
                    BitmapResource::Missing => Found::Missing,
                    BitmapResource::NotModule => Found::NotModule,
                };
                Ok(Carried::Now(ResourceReply::Found(found), keep))
            }
            ResourceAsk::Pixels(allocate) => Ok(match allocate.carry(ctx, keep)? {
                Carried::Now(blocks, keep) => Carried::Now(ResourceReply::Pixels(blocks), keep),
                Carried::Later(later) => Carried::Later(later),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<ResourceReply, End> {
        <Allocate as Carry<Gdiplus>>::received(arrived).map(ResourceReply::Pixels)
    }
}
