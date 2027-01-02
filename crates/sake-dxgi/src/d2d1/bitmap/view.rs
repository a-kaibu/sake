//! ビットマップの値の方法が借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};
use sake_d2d1_core::bitmaps::mapping::Mapping;
use sake_d2d1_core::bitmaps::{Bitmaps, Held, Shape};
use sake_d2d1_core::places::per_dip;
use sake_d2d1_core::surface::{CANNOT_DRAW, READBACK};
use sake_vector::image::Image;

use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::object::{Object, Thing};

impl Bitmaps for D2d1 {
    fn shape(&self, at: u32) -> Result<Shape, Halt> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Shared(shared))) => Ok(Shape { pixels: shared.pixels, format: shared.format, scale: per_dip(shared.dots), dots: shared.dots }),
            Some(Object::Owned(_, Thing::Bitmap(held))) => {
                let image = self.shelf.image(&held.image).ok_or(Halt::Refused(D2d1Case::NotObject.into()))?;
                Ok(Shape { pixels: image.pixels(), format: image.format(), scale: held.scale, dots: held.dots })
            }
            _ => Err(Halt::Refused(D2d1Case::NotObject.into())),
        }
    }

    fn image(&mut self, at: u32) -> Result<&mut Image, Halt> {
        match self.objects.kind_mut(at) {
            Some(Object::Owned(_, Thing::Bitmap(held))) => self.shelf.image_mut(&mut held.image).ok_or(Halt::Refused(D2d1Case::NotObject.into())),
            Some(Object::Owned(_, Thing::Shared(_))) => self.snapshot.iter_mut().find(|(held, _)| *held == at).map(|(_, held)| &mut held.image).and_then(|image| self.shelf.image_mut(image)).ok_or(Halt::Refused(D2d1Case::SurfacePixels.into())),
            _ => Err(Halt::Refused(D2d1Case::NotObject.into())),
        }
    }

    fn surfaced(&self, at: u32) -> Result<bool, Halt> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Shared(shared))) if shared.options & CANNOT_DRAW == 0 => Ok(true),
            Some(Object::Owned(_, Thing::Shared(_))) => Err(Halt::Refused(D2d1Case::SurfacePixels.into())),
            _ => Ok(false),
        }
    }

    fn forget(&mut self) {
        self.snapshot.clear();
    }

    fn mapping(&self, at: u32) -> Result<Mapping, Halt> {
        match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Bitmap(held))) if held.options == Some(READBACK) => Ok(match held.mapped {
                Some(block) => Mapping::Mapped(block),
                None => Mapping::Readable,
            }),
            Some(Object::Owned(_, Thing::Bitmap(_) | Thing::Shared(_))) => Ok(Mapping::Unmappable),
            _ => Err(Halt::Refused(D2d1Case::NotObject.into())),
        }
    }

    fn set_mapped(&mut self, at: u32, block: Option<u32>) {
        if let Some(Object::Owned(_, Thing::Bitmap(held))) = self.objects.kind_mut(at) {
            held.mapped = block;
        }
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Held)]
pub(in crate::d2d1) fn bitmaps<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Held<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Held { bitmaps: dll, guest: Guest::new(env, process) }
}
