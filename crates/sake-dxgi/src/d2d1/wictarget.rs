//! WIC のビットマップへの描画先。ビットマップの方法を呼ぶ順と画素の写し方は [`sake_d2d1_core::wictarget`]。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_winapi::invoke::{Invoke, Returned};
use sake_d2d1_core::wictarget::{Drawn, Wicking};
use sake_save::Save;
use sake_vector::form::{self, PREMULTIPLIED};
use sake_vector::image::Image;

use super::D2d1;
use super::bitmap::Bitmap;
use super::cases::D2d1Case;
use super::device::Device;
use super::object::{Object, Thing, create, release};
use super::target::{Place, Target};

/// 方法の名前。
const CREATE: &str = "ID2D1Factory2::CreateWicBitmapRenderTarget";

/// 大きさと形式の決まった描画先を作る。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Drawn) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, D2d1>, Drawn { job, format, dots, pixels }: Drawn) -> Result<u32, End> {
    // 透けを見ない描画先も、描く画素の透けは元の画素の透けに掛けて重ねる (guest/d2dwictarget.golden の BGR32)。
    let drawn = form::Format { alpha: PREMULTIPLIED, ..format };
    let image = Image::new(pixels, drawn).ok_or(unsupported(CREATE, D2d1Case::HugeImage))?;
    let device = create(ctx, CREATE, Object::Device(Device::new(job.factory, None)))?;
    let bitmap = create(ctx, CREATE, Object::Owned(device, Thing::Bitmap(Bitmap::plain(image, dots))))?;
    let place = Place::Wic { kind: job.kind, source: job.source, bitmap, held: None };
    let made = Target::new(job.factory, place, (pixels, format), dots);
    let addr = create(ctx, CREATE, Object::Owned(device, Thing::Target(Box::new(made))))?;
    release(ctx, (ComObject(bitmap),))?;
    release(ctx, (ComObject(device),))?;
    Ok(addr)
}

impl Carry<D2d1> for Wicking {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        match self {
            Self::Call(invoke) => invoke.carry(ctx, keep),
            Self::Make(drawn) => Ok(Carried::Now(Returned { value: make(ctx, drawn)?, blocks: Vec::new() }, keep)),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D2d1>>::received(arrived)
    }
}
