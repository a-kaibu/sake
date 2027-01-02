//! ウィンドウと DC の描画先の方法の、ホストへの頼み。方法は [`sake_d2d1_core::hosted`]。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake::win::state;
use sake_d2d1_core::hosted::{Canvas, Child, Hosted, Plan, Wanted};
use sake_save::Save;
use sake_winapi::args::ComObject;

use super::D2d1;
use super::bitmap::Bitmap;
use super::cases::D2d1Case;
use super::device::Device;
use super::form;
use super::image::Image;
use sake_d2d1_core::shelf::Stored;
use super::needs;
use super::object::{Object, Thing, create, release, thing};
use sake_d2d1_core::canvases::{Occlusion, Support};
use super::target::{Place, Target, renew, target};

/// 描画先を作る頼みの方法の名前。
const CREATE: &str = "ID2D1Factory2::CreateRenderTarget";
/// 描く画素を持ち直す方法の名前。
const RENEW: &str = "ID2D1RenderTarget";

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Hosted)]
pub(super) fn hosted<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Hosted<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Hosted { objects: dll, guest: Guest::new(env, process) }
}

/// 頼まれた装置と描画先を作り、描画先のポインタを返す。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Plan) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, D2d1>, Plan { factory, canvas, format, dots }: Plan) -> Result<u32, End> {
    let image = match canvas {
        Canvas::Window { pixels, .. } => Some(Image::new(pixels, format).ok_or(unsupported(CREATE, D2d1Case::HugeImage))?),
        Canvas::Dc { .. } => None,
    };
    let device = create(ctx, CREATE, Object::Device(Device::new(factory, None)))?;
    let bitmap = match image {
        Some(image) => create(ctx, CREATE, Object::Owned(device, Thing::Bitmap(Bitmap::plain(image, dots))))?,
        None => 0,
    };
    let (place, pixels, support) = match canvas {
        Canvas::Window { kind, usage, hwnd, pixels } => (Place::Window { kind, hwnd, lost: false, occlusion: Occlusion::Shown, bitmap }, pixels, Support { kind, usage }),
        Canvas::Dc { kind, usage } => (Place::Dc { kind, dc: 0, origin: [0, 0], bitmap }, [0, 0], Support { kind, usage }.dc()),
    };
    let made = Target { support: Some(support), ..Target::new(factory, place, (pixels, format), dots) };
    let addr = create(ctx, CREATE, Object::Owned(device, Thing::Target(Box::new(made))))?;
    if bitmap != 0 {
        release(ctx, (ComObject(bitmap),))?;
    }
    release(ctx, (ComObject(device),))?;
    Ok(addr)
}

/// 合わせた描画先のビットマップの選択肢 (D2D1_BITMAP_OPTIONS の TARGET と、`gdi` なら GDI_COMPATIBLE)。
const fn compatible_options(gdi: bool) -> u32 {
    if gdi { 9 } else { 1 }
}

/// 親と同じ装置の、新しいビットマップに描く描画先を作る。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Child) -> Result<u32, End>)]
fn child(ctx: &mut Ctx<'_, '_, D2d1>, Child { parent, pixels, scale, dots, format, gdi }: Child) -> Result<u32, End> {
    let held = target(ctx.dll(), CREATE, parent)?;
    let (factory, support) = (held.factory, held.support.map(|support| support.child(gdi)));
    let image = Image::new(pixels, format).ok_or(unsupported(CREATE, D2d1Case::HugeImage))?;
    let device = thing(ctx.dll(), CREATE, parent)?.0;
    let bitmap = create(ctx, CREATE, Object::Owned(device, Thing::Bitmap(Bitmap { image: Stored::Own(image), scale, dots, options: Some(compatible_options(gdi)), mapped: None })))?;
    let made = Target { support, ..Target::new(factory, Place::Bitmap(bitmap), (pixels, format), dots) };
    let addr = create(ctx, CREATE, Object::Owned(device, Thing::Target(Box::new(made))))?;
    release(ctx, (ComObject(bitmap),))?;
    Ok(addr)
}

impl Carry<D2d1> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let answer = match self {
            Self::Exists(hwnd) => u32::from(needs::client_size(ctx, hwnd).is_some()),
            Self::Minimized(hwnd) => u32::from(needs::window_minimized(ctx, hwnd)),
            Self::IsDc(dc) => u32::from(needs::is_dc(ctx, dc)),
            Self::Make(plan) => make(ctx, plan)?,
            Self::Child(plan) => child(ctx, plan)?,
            Self::Renew { target: this, pixels } => {
                let held = target(ctx.dll(), RENEW, this)?;
                // 透けを見ない DC の描画先も、描く画素の透けは DC の画素の透けに掛けて重ねる (guest/d2ddc.golden の filled)。
                let drawn = match held.place {
                    Place::Dc { .. } => form::Format { alpha: form::PREMULTIPLIED, ..held.format },
                    Place::Window { .. } | Place::Bitmap(_) | Place::Context | Place::Recording(_) | Place::Bound(_) | Place::Wic { .. } => held.format,
                };
                let dots = held.dots;
                let image = Image::new(pixels, drawn).ok_or(unsupported(RENEW, D2d1Case::HugeImage))?;
                renew(ctx, RENEW, this, Bitmap::plain(image, dots))?;
                0
            }
        };
        Ok(Carried::Now(answer, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("描画先の頼みは後から届かない"))
    }
}
