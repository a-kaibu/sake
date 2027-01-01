//! エフェクトの出力を DrawImage する (guest/d2deffect.golden、guest/d2dcompose.golden、
//! guest/d2daffine.golden、
//! guest/d2dfilter.golden、
//! guest/d2dtone.golden、
//! guest/d2dtransfer.golden、
//! guest/d2dtile.golden、
//! guest/d2dmove.golden、
//! guest/d2dnoise.golden、
//! guest/d2dkernel.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::blit::{Blit, Composite};
use sake_vector::effect::blends::blended;
use sake_vector::effect::colors::{Pair, arithmetic};
use sake_vector::effect::shapes::{Choice, Sampling, Trim, cropped, warped};
use sake_vector::effect::spread::Window;
use sake_vector::effect::{Above, composed, flood};
use sake_vector::form::{BGRA, PREMULTIPLIED};
use sake_vector::image::{Area, Image};
use sake_vector::matrix::IDENTITY;
use sake_vector::paint::{Canvas, Source};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_winapi::step::{Answer, Halt};

use super::{Painting, paint, target};
use crate::cases::D2d1Case;
use crate::drawing::refused;
use crate::effects::Effect;
use crate::image::{Aligned, Placement, aligned};
use crate::lists::plain;

/// 描画先 `this` に、エフェクトの出力 `image` をずれ `offset` で描く。
///
/// # 契約
/// - 拒む: 測った描画先 (96 点、BGRA の掛けた透け、レイヤー無し、変換無し) でないか、入力の足りないエフェクト
/// - 後: 出力の画素を重ねる命令を積む @test(sake_d2d1_core::paints::tests::effects::effects_queue_steps) @test(sake::guests d2deffect::the_default_host_matches_windows)
pub(super) fn draw(painting: &mut dyn Painting, (this, image): (u32, u32), offset: Option<[Real; 2]>) -> Result<Answer, Halt> {
    let effect = painting.output(image).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let held = target(painting, this).map_err(refused)?;
    plain(held).map_err(|_| refused(D2d1Case::UnmeasuredEffect))?;
    if held.queue.layered() || held.format.code != BGRA || held.format.alpha != PREMULTIPLIED || held.place.bitmap().is_some_and(|bitmap| effect.inputs().0 == bitmap || effect.inputs().1 == bitmap) {
        return Err(refused(D2d1Case::UnmeasuredEffect));
    }
    paint(painting, this, |painting, canvas| {
        if canvas.world != IDENTITY {
            return Err(D2d1Case::UnmeasuredEffect);
        }
        Ok(planned(painting, canvas, effect, offset)?.into_iter().collect())
    })
}

/// エフェクトの出力を置く命令。描く物が無ければ `None`。
fn planned(painting: &dyn Painting, canvas: &Canvas, effect: Effect, offset: Option<[Real; 2]>) -> Result<Option<Step>, D2d1Case> {
    match effect {
        // 限りなく広がるので、ずれは画素を変えない。
        Effect::Flood(color) => {
            let Area { left, top, right, bottom } = canvas.area;
            let whole = [left, top, right, bottom].map(|edge| Real::from_int(edge.min(i32::MAX.unsigned_abs()).cast_signed()));
            Ok(canvas.place(whole)?.map(|placed| Step::Fill(placed, Box::new(Source::Solid(flood(color))))))
        }
        Effect::Noise(noise) => {
            let (image, origin) = noise.laid().ok_or(D2d1Case::UnmeasuredEffect)?;
            shifted(canvas, image, (origin, offset))
        }
        Effect::ColorMatrix { matrix, input } => {
            let pixels = picture(painting, input)?;
            let placed = placed(canvas, pixels, offset)?;
            Ok(Some(laid(canvas, matrix.recolored(pixels), placed)))
        }
        Effect::Crop { area, hard, input } => {
            let image = cropped(picture(painting, input)?, Trim { area, hard }).ok_or(D2d1Case::UnmeasuredEffect)?;
            let placed = placed(canvas, &image, offset)?;
            Ok(Some(laid(canvas, image, placed)))
        }
        Effect::Affine { warp, nearest, hard, input } => {
            let sampling = Sampling::of(Choice { nearest, hard }).ok_or(D2d1Case::UnmeasuredEffect)?;
            let (image, [left, top]) = warped(picture(painting, input)?, warp, sampling).ok_or(D2d1Case::UnmeasuredEffect)?;
            shifted(canvas, image, ([left, top], offset))
        }
        Effect::Scale { scaling, nearest, hard, input } => {
            let warp = scaling.warp().ok_or(D2d1Case::UnmeasuredEffect)?;
            planned(painting, canvas, Effect::Affine { warp, nearest, hard, input }, offset)
        }
        // 長方形の左上をずれの所へ置く。
        Effect::Atlas { area: [left, top, right, bottom], input } => {
            let pixels = picture(painting, input)?;
            let Aligned { origin: [x, y], part: [_, _, wide, high] } = placed(canvas, pixels, offset)?;
            let placed = Aligned { origin: [x.saturating_sub(left), y.saturating_sub(top)], part: [left, top, right.min(wide), bottom.min(high)] };
            Ok(Some(laid(canvas, pixels.clone(), placed)))
        }
        Effect::Arithmetic { coefficients, inputs: [first, second] } => {
            let pair = Pair { first: picture(painting, first)?, second: picture(painting, second)? };
            let image = arithmetic(pair, coefficients).ok_or(D2d1Case::UnmeasuredEffect)?;
            let placed = placed(canvas, &image, offset)?;
            Ok(Some(laid(canvas, image, placed)))
        }
        Effect::Tone { tone, input } => {
            let pixels = picture(painting, input)?;
            let placed = placed(canvas, pixels, offset)?;
            Ok(Some(laid(canvas, tone.toned(pixels), placed)))
        }
        Effect::Transfer { transfer, input } => {
            let pixels = picture(painting, input)?;
            let placed = placed(canvas, pixels, offset)?;
            Ok(Some(laid(canvas, transfer.moved(pixels), placed)))
        }
        Effect::Spread { spread, input } => {
            let pixels = picture(painting, input)?;
            let origin = placed(canvas, pixels, offset)?.origin;
            let image = spread.laid(pixels, Window { origin, area: canvas.area }).ok_or(D2d1Case::UnmeasuredEffect)?;
            let [wide, high] = image.pixels().map(u32::cast_signed);
            let origin = [canvas.area.left.cast_signed(), canvas.area.top.cast_signed()];
            Ok(Some(laid(canvas, image, Aligned { origin, part: [0, 0, wide, high] })))
        }
        Effect::Neighbor { neighborhood, input } => {
            let (image, [left, top]) = neighborhood.laid(picture(painting, input)?).ok_or(D2d1Case::UnmeasuredEffect)?;
            shifted(canvas, image, ([left, top], offset))
        }
        Effect::Blend { mode, inputs: [first, second] } => {
            let pair = Pair { first: picture(painting, first)?, second: picture(painting, second)? };
            let image = blended(mode, pair).ok_or(D2d1Case::UnmeasuredEffect)?;
            let placed = placed(canvas, &image, offset)?;
            Ok(Some(laid(canvas, image, placed)))
        }
        Effect::Composite { mode, inputs: [first, second] } => {
            let under = picture(painting, first)?;
            let above = match painting.output(second) {
                None => Above::Picture(picture(painting, second)?),
                // 限りなく広がる色は、下の画の中だけに結果が出る SOURCE_IN を測った。
                Some(Effect::Flood(color)) if mode == Composite::SourceIn => Above::Solid(flood(color)),
                Some(_) => return Err(D2d1Case::UnmeasuredEffect),
            };
            let image = composed(mode, under, above).ok_or(D2d1Case::UnmeasuredEffect)?;
            let placed = placed(canvas, &image, offset)?;
            Ok(Some(laid(canvas, image, placed)))
        }
    }
}

/// 入力のビットマップ `input` の画素。96 点の BGRA の掛けた透けだけを測った。
fn picture(painting: &dyn Painting, input: u32) -> Result<&Image, D2d1Case> {
    if input == 0 {
        return Err(D2d1Case::UnmeasuredEffect);
    }
    let (pixels, scale) = painting.pictured(input)?;
    if pixels.format().code != BGRA || pixels.format().alpha != PREMULTIPLIED || !scale.iter().all(|scale| scale.equals(Real::ONE)) {
        return Err(D2d1Case::UnmeasuredEffect);
    }
    Ok(pixels)
}

/// 大きさが `pixels` の画を、ずれ `offset` で置く所。
fn placed(canvas: &Canvas, pixels: &Image, offset: Option<[Real; 2]>) -> Result<Aligned, D2d1Case> {
    let offset = offset.absent(Absent::Omitted, [Real::ZERO; 2]);
    let placement = Placement { matrix: canvas.matrix, scale: [Real::ONE; 2], offset, rectangle: None, pixels: pixels.pixels() };
    aligned(placement).ok_or(D2d1Case::UnmeasuredEffect)
}

/// 左上が入力の `shift` にある画 `image` を、ずれ `offset` で描く命令。
fn shifted(canvas: &Canvas, image: Image, ([left, top], offset): ([i32; 2], Option<[Real; 2]>)) -> Result<Option<Step>, D2d1Case> {
    let mut placed = placed(canvas, &image, offset)?;
    let [x, y] = placed.origin;
    placed.origin = [x.saturating_add(left), y.saturating_add(top)];
    Ok(Some(laid(canvas, image, placed)))
}

/// 画 `image` を重ねる命令。
fn laid(canvas: &Canvas, image: Image, placed: Aligned) -> Step {
    Step::Blit(Box::new(Blit { image, origin: placed.origin, part: placed.part, composite: Composite::Over, area: canvas.area }))
}
