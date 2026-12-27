//! 描画先の性質の読み取りと、互換の描画先の作成。

use sake_num::{Absent, OrAbsent as _};
use crate::d2d1::D2d1;
use crate::d2d1::bitmap::Bitmap;
use crate::d2d1::factory::{E_INVALIDARG, reals, refuse};
use crate::d2d1::form::{self, Extent, Wish};
use crate::d2d1::image::Image;
use crate::d2d1::object::{Object, Thing, create, given, release, thing};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::{Place, Target, optional, target};

/// 合わせた描画先の選び方 (D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS) の全ての印。
const CHILD_OPTIONS: u32 = 1;

/// 番地 `from` の描画先の記述 (D2D1_RENDER_TARGET_PROPERTIES) の 7 語。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば語の並び、触れられなければ access violation の答え @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<[u32; _], Reply>, End>)]
pub(in crate::d2d1) fn render_properties(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<[u32; 7], Reply>, End> {
    ctx.read_or_raise::<[u32; 7]>(from)
}

/// ID2D1RenderTarget::CreateCompatibleRenderTarget。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先か、測っていない形式か、画素を持てない大きさなら `End`
/// - 後: 描画先と同じ装置の、新しいビットマップに描く描画先を作って S_OK。大きさは [`form::extent`]、形式は [`form::child_format`] で、知らない選び方は E_INVALIDARG。誤りなら NULL を書く @kani(d2d_child_formats) @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_compatible_render_target(ctx: &mut Ctx<'_, '_, D2d1>, (this, size, pixels, format, options, out): (ComObject, Va, Va, Va, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateCompatibleRenderTarget";
    let parent = target(ctx.dll(), API, this.0)?;
    let (factory, held, held_pixels, [across, down]) = (parent.factory, parent.format, parent.pixels, parent.dots);
    if matches!(target(ctx.dll(), API, this.0)?.place, Place::Bound(_)) {
        return Err(unsupported(API, D2d1Case::UnmeasuredTarget));
    }
    given(API, &[out])?;
    let size = match optional::<2>(ctx, size)? {
        Ok(size) => size.map(reals),
        Err(raised) => return Ok(raised),
    };
    let pixels = match optional::<2>(ctx, pixels)? {
        Ok(pixels) => pixels,
        Err(raised) => return Ok(raised),
    };
    let [code, alpha] = match optional::<2>(ctx, format)? {
        Ok(format) => format.absent(Absent::Omitted, [0, 0]),
        Err(raised) => return Ok(raised),
    };
    if options.0 & !CHILD_OPTIONS != 0 {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let format = match form::child_format(held, form::Requested { code, alpha }).map_err(|case| unsupported(API, D2d1Case::from(case)))? {
        Ok(format) => format,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let [wide, tall] = match size {
        Some(size) => size.map(Some),
        None => [None; 2],
    };
    let [width, height] = match pixels {
        Some(pixels) => pixels.map(Some),
        None => [None; 2],
    };
    let [held_width, held_height] = held_pixels;
    let sides = form::extent(Wish { dips: wide, pixels: width }, held_width, across)
        .and_then(|x| form::extent(Wish { dips: tall, pixels: height }, held_height, down).map(|y| [x, y]));
    let sides = match sides {
        Ok(sides) => sides,
        Err(failure) => return refuse(ctx, API, out, failure),
    };
    let (pixels, dots) = (sides.map(|side: Extent| side.pixels), sides.map(|side| side.dots));
    let image = Image::new(pixels, format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let device = thing(ctx.dll(), API, this.0)?.0;
    let bitmap = Bitmap { image, scale: sides.map(|side| side.scale), dots, options: None };
    let bitmap = create(ctx, API, Object::Owned(device, Thing::Bitmap(bitmap)))?;
    let made = Target::new(factory, Place::Bitmap(bitmap), (pixels, format), dots);
    let addr = create(ctx, API, Object::Owned(device, Thing::Target(Box::new(made))))?;
    release(ctx, (ComObject(bitmap),))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}
