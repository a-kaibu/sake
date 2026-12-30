//! DXGI の面へ直に描く文脈を作る。方法は [`sake_d2d1_core::surfaces`]。
//!
//! 装置とビットマップは文脈だけが持つ (guest/d2dstraight.golden の factory.refs・surface.refs・device.refs)。

use super::D2d1;
use super::device::Device;
use super::form::Format;
use super::needs;
use super::object::{Object, Thing, create, release};
use super::surface::{INVALID_TARGET, SURFACE_REFS, Shared, surfacing};
use super::target::{Place, Target};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d2d1_core::surfaces::{CreateContextAlone, Straight};

/// 文脈を作る関数。
pub static APIS: [Api; 1] = [
    api!(D2d1, "D2D1CreateDeviceContext", narrow step(surfacing) CreateContextAlone, loads Unmeasured),
];

/// 面 `found` の装置 `source` を元にした装置の、工場 `maker` の文脈を作る。`shown` があれば、その形式・選択肢・点の数の面のビットマップを
/// 描く先にする。無ければ描く先の無い文脈で、D2DERR_INVALID_TARGET を覚える。
///
/// # 契約
/// - 拒む: 区画を作れないか、参照の数があふれれば `End`
/// - 後: 文脈のポインタ。装置とビットマップは文脈だけが持つ @test(sake::guests d2dstraight::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Straight) -> Result<u32, End>)]
fn build(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, maker: u32, Straight { source, found, shown, dots, .. }: Straight) -> Result<u32, End> {
    needs::keep_reference(ctx, source)?;
    let device = create(ctx, api, Object::Device(Device::new(maker, Some(source))))?;
    let (bitmap, place, pixels, format) = match shown {
        Some((format, options)) => {
            for _ in 0..SURFACE_REFS {
                needs::keep_reference(ctx, found.id)?;
            }
            let held = Shared { surface: found.id, pixels: found.pixels, format, dots, options };
            let bitmap = create(ctx, api, Object::Owned(device, Thing::Shared(held)))?;
            (Some(bitmap), Place::Bound(bitmap), found.pixels, format)
        }
        None => (None, Place::Context, [0, 0], Format { code: 0, alpha: 0 }),
    };
    let mut target = Target::new(maker, place, (pixels, format), dots);
    if bitmap.is_none() {
        target.record(INVALID_TARGET);
    }
    let addr = create(ctx, api, Object::Owned(device, Thing::Target(Box::new(target))))?;
    if let Some(bitmap) = bitmap {
        release(ctx, (ComObject(bitmap),))?;
    }
    release(ctx, (ComObject(device),))?;
    Ok(addr)
}

/// 頼まれた文脈を作って、ポインタを返す。工場が無ければ、装置だけが持つ新しい工場を作る。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Straight) -> Result<u32, End>)]
pub(super) fn straight(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, made: Straight) -> Result<u32, End> {
    if let Some(maker) = made.maker {
        return build(ctx, api, maker, made);
    }
    let maker = create(ctx, api, Object::Factory)?;
    let addr = build(ctx, api, maker, made)?;
    release(ctx, (ComObject(maker),))?;
    Ok(addr)
}
