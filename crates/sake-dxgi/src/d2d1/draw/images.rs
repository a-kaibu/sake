//! ビットマップを描く呼び出し。

use sake_vector::picture::Extend;
use crate::d2d1::D2d1;
use crate::d2d1::factory::{E_INVALIDARG, reals};
use crate::d2d1::paint::{Canvas, Placed, Source};
use crate::d2d1::picture::Drawing;
use crate::d2d1::queue::Step;
use crate::d2d1::target::{change, optional};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
use super::{BOUND_AS_TARGET, LAST_SAMPLING, paint, ready};

/// ビットマップ `drawing` の範囲 `source` を、決まり `canvas` で `place` に描くときの、塗る長方形と色。
///
/// # 契約
/// - 拒む: 遠過ぎる長方形か、固定小数点で引けない位置か、色を 1 バイトずつ持たない形式
/// - 後: 長方形を塗るのと同じ縁の置き方と、引いた色。描く物が無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(in crate::d2d1) fn spread(canvas: &Canvas, drawing: Drawing, place: Option<[Real; 4]>, source: Option<[Real; 4]>) -> Result<Option<(Placed, Source)>, D2d1Case> {
    let Some(taken) = drawing.taken(place, source) else { return Ok(None) };
    let Some(placed) = canvas.place(taken.place)? else { return Ok(None) };
    Ok(drawing.picture(canvas, &placed, &taken)?.map(|picture| (placed, Source::Picture(picture))))
}

/// ID2D1RenderTarget::DrawBitmap。
///
/// # 契約
/// - 拒む: 描画先かビットマップのポインタでないか、遠過ぎる長方形か、色を 1 バイトずつ持たない形式なら `End`
/// - 後: ビットマップの範囲を長方形に伸ばして描く。知らない引き方は E_INVALIDARG、描く先のビットマップは D2DERR_BITMAP_BOUND_AS_TARGET を覚える @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Real, EnumNumber, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn draw_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, bitmap, place, opacity, sampling, source): (ComObject, ComObject, Va, Real, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::DrawBitmap";
    let place = match optional::<4>(ctx, place)? {
        Ok(place) => place.map(reals),
        Err(raised) => return Ok(raised),
    };
    let source = match optional::<4>(ctx, source)? {
        Ok(source) => source.map(reals),
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this.0, Some(bitmap.0))? {
        return Ok(Reply::Return(0));
    }
    let held = change(ctx, API, this.0)?;
    if sampling.0 > LAST_SAMPLING {
        held.record(E_INVALIDARG);
        return Ok(Reply::Return(0));
    }
    if held.place.bitmap() == Some(bitmap.0) {
        held.record(BOUND_AS_TARGET);
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, this.0, |dll, canvas| {
        let held = crate::d2d1::bitmap::source(dll, API, bitmap.0)?;
        let drawing = Drawing { image: held.image.clone(), scale: held.scale, opacity, linear: sampling.0 == LAST_SAMPLING, opaque: false, extend: [Extend::Clamp; 2] };
        let planned = spread(&canvas, drawing, place, source).map_err(|case| unsupported(API, case))?;
        Ok(planned.map(|(placed, source)| Step::Fill(placed, Box::new(source))))
    })
}

/// ID2D1DeviceContext::DrawBitmap (D2D1_INTERPOLATION_MODE を受ける方)。
///
/// # 契約
/// - 拒む: 混ぜ方が最も近い画素 (0) と線形 (1) でないか、視点の行列があれば `End`。他は [`draw_bitmap`] の拒むもの
/// - 後: [`draw_bitmap`] と同じ画素 @test(sake::guests d2dbitmap1::the_default_host_matches_windows)
pub(in crate::d2d1) fn draw_interpolated_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, bitmap, place, opacity, mode, source, view): (ComObject, ComObject, Va, Real, EnumNumber, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::DrawBitmap";
    if mode.0 > LAST_SAMPLING {
        return Err(unsupported(API, D2d1Case::Interpolation));
    }
    if view.get() != 0 {
        return Err(unsupported(API, D2d1Case::Perspective));
    }
    draw_bitmap(ctx, (this, bitmap, place, opacity, mode, source))
}
