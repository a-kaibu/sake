//! 装置の文脈の DrawImage。判定は [`sake_d2d1_core::image`]、画素の重ね方は [`sake_vector::blit`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use sake_num::{Absent, OrAbsent as _};
use sake_d2d1_core::image::{Asked, Numbers, Placement, aligned, asked};
use sake_vector::blit::{Blit, Composite};
use sake_vector::form::PREMULTIPLIED;
use sake_vector::queue::Step;
use sake_vector::real::Real;

use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::factory::{E_INVALIDARG, reals};
use crate::d2d1::target::{change, optional, target};

use super::{BOUND_AS_TARGET, paint, ready};

/// ID2D1DeviceContext::DrawImage。
///
/// # 契約
/// - 拒む: ビットマップでない絵、測っていない補間の方式と重ね方、画素がちょうど重ならない置き方、切り抜きかレイヤーの中の絵の外を変える重ね方は `End`
/// - 後: 範囲の外の番号は EndDraw の E_INVALIDARG、描き先のビットマップは D2DERR_BITMAP_BOUND_AS_TARGET。他は画素を重ね方の式で重ねる @test(sake::guests d2dimage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Va, EnumNumber, EnumNumber)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn draw_image(ctx: &mut Ctx<'_, '_, D2d1>, (this, image, offset, rectangle, interpolation, composite): (ComObject, ComObject, Va, Va, EnumNumber, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::DrawImage";
    let (offset, rectangle) = match places(ctx, offset, rectangle)? {
        Ok(places) => places,
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this.0, Some(image.0))? {
        return Ok(Reply::Return(0));
    }
    let how = match asked(Numbers { interpolation: interpolation.0, composite: composite.0 }) {
        Asked::Draw(how) => how,
        Asked::Invalid => {
            change(ctx, API, this.0)?.record(E_INVALIDARG);
            return Ok(Reply::Return(0));
        }
        Asked::Interpolation => return Err(unsupported(API, D2d1Case::Interpolation)),
        Asked::Unmeasured => return Err(unsupported(API, D2d1Case::UnmeasuredOptions)),
    };
    let held = change(ctx, API, this.0)?;
    if held.place.bitmap() == Some(image.0) {
        held.record(BOUND_AS_TARGET);
        return Ok(Reply::Return(0));
    }
    let offset = offset.absent(Absent::Omitted, [Real::ZERO; 2]);
    queue(ctx, API, this.0, Call { image: image.0, offset, rectangle, how })
}

/// 読んだずらしと描く範囲。
type Places = (Option<[Real; 2]>, Option<[Real; 4]>);

/// ずらし `offset` と描く範囲 `rectangle` を読む。読めなければゲストに起きる例外。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va, Va) -> Result<Result<Places, Reply>, End>)]
fn places(ctx: &mut Ctx<'_, '_, D2d1>, offset: Va, rectangle: Va) -> Result<Result<Places, Reply>, End> {
    let offset = optional::<2>(ctx, offset)?;
    let rectangle = optional::<4>(ctx, rectangle)?;
    Ok(offset.and_then(|offset| rectangle.map(|rectangle| (offset.map(reals), rectangle.map(reals)))))
}

/// 番号を確かめた後の呼び出し。
struct Call {
    /// ビットマップのポインタ。
    image: u32,
    /// ずらし。
    offset: [Real; 2],
    /// 描く範囲。
    rectangle: Option<[Real; 4]>,
    /// 重ね方。
    how: Composite,
}

/// 置き方を確かめて、重ねる命令を溜める。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Call) -> Result<Reply, End>)]
fn queue(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, call: Call) -> Result<Reply, End> {
    let unmeasured = || unsupported(api, D2d1Case::UnmeasuredOptions);
    let layered = target(ctx.dll(), api, this)?.queue.layered();
    paint(ctx, api, this, |dll, canvas| {
        let held = crate::d2d1::bitmap::source(dll, api, call.image)?;
        let order = target(dll, api, this)?.format;
        if held.image.format() != order || order.alpha != PREMULTIPLIED {
            return Err(unmeasured());
        }
        let [width, height] = canvas.pixels;
        if !call.how.bounded() && (layered || canvas.area != sake_vector::image::Area::whole([width, height].into())) {
            return Err(unmeasured());
        }
        let placement = Placement { matrix: canvas.matrix, scale: held.scale, offset: call.offset, rectangle: call.rectangle, pixels: held.image.pixels() };
        let placed = aligned(placement).ok_or_else(unmeasured)?;
        Ok(Some(Step::Blit(Box::new(Blit { image: held.image.clone(), origin: placed.origin, part: placed.part, composite: call.how, area: canvas.area }))))
    })
}
