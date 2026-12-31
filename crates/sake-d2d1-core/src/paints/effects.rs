//! エフェクトの出力を DrawImage する (guest/d2deffect.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::blit::{Blit, Composite};
use sake_vector::effect::flood;
use sake_vector::form::{BGRA, PREMULTIPLIED};
use sake_vector::image::Area;
use sake_vector::matrix::IDENTITY;
use sake_vector::paint::{Canvas, Source};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_winapi::step::{Answer, Halt};

use super::{Painting, paint, target};
use crate::cases::D2d1Case;
use crate::drawing::refused;
use crate::effects::Effect;
use crate::image::{Placement, aligned};
use crate::lists::plain;

/// 描画先 `this` に、エフェクトの出力 `image` をずれ `offset` で描く。
///
/// # 契約
/// - 拒む: 測った描画先 (96 点、BGRA の掛けた透け、レイヤー無し、変換無し) でないか、入力の無い ColorMatrix
/// - 後: 出力の画素を重ねる命令を積む @test(sake_d2d1_core::paints::tests::effects::effects_queue_steps) @test(sake::guests d2deffect::the_default_host_matches_windows)
pub(super) fn draw(painting: &mut dyn Painting, (this, image): (u32, u32), offset: Option<[Real; 2]>) -> Result<Answer, Halt> {
    let effect = painting.output(image).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let held = target(painting, this).map_err(refused)?;
    plain(held).map_err(|_| refused(D2d1Case::UnmeasuredEffect))?;
    if held.queue.layered() || held.format.code != BGRA || held.format.alpha != PREMULTIPLIED || effect.input().is_some_and(|input| held.place.bitmap() == Some(input)) {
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
        Effect::ColorMatrix { matrix, input } => {
            if input == 0 {
                return Err(D2d1Case::UnmeasuredEffect);
            }
            let (pixels, scale) = painting.pictured(input)?;
            if pixels.format().code != BGRA || pixels.format().alpha != PREMULTIPLIED || !scale.iter().all(|scale| scale.equals(Real::ONE)) {
                return Err(D2d1Case::UnmeasuredEffect);
            }
            let offset = offset.absent(Absent::Omitted, [Real::ZERO; 2]);
            let placement = Placement { matrix: canvas.matrix, scale, offset, rectangle: None, pixels: pixels.pixels() };
            let placed = aligned(placement).ok_or(D2d1Case::UnmeasuredEffect)?;
            let image = matrix.recolored(pixels);
            Ok(Some(Step::Blit(Box::new(Blit { image, origin: placed.origin, part: placed.part, composite: Composite::Over, area: canvas.area }))))
        }
    }
}
