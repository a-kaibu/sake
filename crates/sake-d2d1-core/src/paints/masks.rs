//! FillOpacityMask。単色のブラシの色に、マスクのビットマップの透けを掛けて長方形を塗る。

use sake_vector::paint::Source;
use sake_vector::picture::{Drawing, Extend};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::pictures::optional;
use super::{DONE, Painter, Painting, canvas_of, paint, ready, spread, target};
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::refused;
use crate::lists::recording;

/// 最後の内容の種類 (D2D1_OPACITY_MASK_CONTENT_TEXT_GDI_COMPATIBLE)。
const LAST_CONTENT: u32 = 2;

/// マスクとブラシ。
#[derive(Clone, Copy)]
struct Masking {
    mask: u32,
    brush: u32,
}

/// 読み終えた FillOpacityMask の長方形。
#[derive(Clone, Copy)]
struct Rects {
    place: Option<[Real; 4]>,
    source: Option<[Real; 4]>,
}

/// 描画先 `this` が、マスクで塗れるか。塗れない訳は描画先に覚える。
fn admitted(painting: &mut dyn Painting, this: u32, used: Masking, content: u32) -> Result<bool, Halt> {
    if recording(target(painting, this).map_err(refused)?).is_some() {
        return Err(refused(D2d1Case::UnmeasuredList));
    }
    if !ready(painting, this, Some(used.mask)).map_err(refused)? || !ready(painting, this, Some(used.brush)).map_err(refused)? {
        return Ok(false);
    }
    let smooth = canvas_of(painting, this).map_err(refused)?.smooth;
    let held = target(painting, this).map_err(refused)?;
    // 縁を滑らかにする描き方では使えない (guest/d2dopacity.golden の antialiased)。
    let fault = match (smooth, content > LAST_CONTENT) {
        (true, _) => Some(WRONG_STATE),
        (false, true) => Some(E_INVALIDARG),
        (false, false) => None,
    };
    if let Some(fault) = fault {
        held.record(fault);
        return Ok(false);
    }
    if held.place.bitmap() == Some(used.mask) || painting.undrawable(used.mask) {
        return Err(refused(D2d1Case::UnmeasuredMask));
    }
    Ok(true)
}

/// マスクの `rects` の範囲の透けで、ブラシを塗る。
fn masked(painting: &mut dyn Painting, this: u32, used: Masking, rects: Rects) -> Result<Answer, Halt> {
    paint(painting, this, |painting, canvas| {
        let (image, scale) = painting.pictured(used.mask)?;
        let image = image.coverage().ok_or(D2d1Case::UnmeasuredMask)?;
        let drawing = Drawing { image, scale, opacity: Real::ONE, linear: true, opaque: false, extend: [Extend::Clamp; 2] };
        let Some((placed, source)) = spread(canvas, drawing, rects.place, rects.source)? else { return Ok(Vec::new()) };
        let Source::Picture(mask) = source else { return Err(D2d1Case::UnmeasuredMask) };
        if !placed.upright() {
            return Err(D2d1Case::UnmeasuredMask);
        }
        Ok(vec![Step::Fill(placed, Box::new(Source::Masked(painting.tint(used.brush)?, mask)))])
    })
}

/// ID2D1RenderTarget::FillOpacityMask。
///
/// # 契約
/// - 拒む: 描画先かビットマップかブラシでないか、単色でないブラシ、記録の中、測っていないマスクと置き方
/// - 後: 縁を滑らかにする描き方なら D2DERR_WRONG_STATE、知らない内容の種類なら E_INVALIDARG を覚える。他はブラシの色にマスクの透けを掛けて塗る @test(sake::guests d2dopacity::the_default_host_matches_windows)
pub fn fill_opacity_mask(mut painter: Painter<'_>, (this, mask, brush, content, place, source): (ComObject, ComObject, ComObject, EnumNumber, Va, Va)) -> Result<Answer, Halt> {
    let rects = Rects { place: optional::<4>(&mut painter.guest, place)?, source: optional::<4>(&mut painter.guest, source)? };
    let used = Masking { mask: mask.0, brush: brush.0 };
    if !admitted(painter.painting, this.0, used, content.0)? {
        return DONE;
    }
    masked(painter.painting, this.0, used, rects)
}

/// ID2D1DeviceContext::FillOpacityMask。
///
/// # 契約
/// - 拒む: [`fill_opacity_mask`] と同じ
/// - 後: 内容の種類を渡さない [`fill_opacity_mask`] @test(sake::guests d2dopacity::the_default_host_matches_windows)
pub fn fill_context_opacity_mask(painter: Painter<'_>, (this, mask, brush, place, source): (ComObject, ComObject, ComObject, Va, Va)) -> Result<Answer, Halt> {
    fill_opacity_mask(painter, (this, mask, brush, EnumNumber(0), place, source))
}
