//! ビットマップを描く方法 (DrawBitmap、DrawImage) と PopLayer。DrawImage の判定は [`crate::image`]、画素の重ね方は [`sake_vector::blit`]。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::between::{Between, between};
use sake_vector::blit::{Blit, Composite};
use sake_vector::form::{Format, PREMULTIPLIED};
use sake_vector::image::{Area, Image};
use sake_vector::matrix::IDENTITY;
use sake_vector::paint::{Canvas, Placed, Source};
use sake_vector::picture::{Drawing, Extend};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{DONE, Painter, Painting, canvas_of, paint, queued, ready, target};
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{refused, words};
use crate::lists::{Replay, plain, steps};
use sake_vector::scene::WRONG_STATE;
use crate::image::{Asked, Numbers, Placement, aligned, asked, exact_when_aligned, one_to_one, Aligned};

/// D2DERR_BITMAP_BOUND_AS_TARGET。
const BOUND_AS_TARGET: u32 = 0x8899_0025;
/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;
/// 色を持たず透けだけのビットマップの形式。DrawBitmap では描けない。
const COVERAGE: Format = Format { code: 65, alpha: PREMULTIPLIED };

/// 最後の引き方 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
const LAST_SAMPLING: u32 = 1;

/// D2D1_INTERPOLATION_MODE_CUBIC。
const CUBIC: u32 = 2;

/// NULL でなければ番地 `from` の `WORDS` 個の数。
pub(super) fn optional<const WORDS: usize>(guest: &mut Guest<'_>, from: Va) -> Result<Option<[Real; WORDS]>, Halt> {
    if from.get() == 0 {
        return Ok(None);
    }
    Ok(Some(words::<WORDS>(guest, from)?.map(Real::from_bits)))
}

/// 絵 `drawing` の `source` を `place` へ置くときの升と色。描く物が無ければ `None`。
///
/// # 契約
/// - 拒む: 遠すぎる置き方と、色を作れない使い方
/// - 後: 置く升と、その画素ごとの色 @test(sake_d2d1_core::paints::tests::bitmaps_and_images_queue_steps) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub fn spread(canvas: &Canvas, drawing: Drawing, place: Option<[Real; 4]>, source: Option<[Real; 4]>) -> Result<Option<(Placed, Source)>, D2d1Case> {
    let Some(taken) = drawing.taken(place, source) else { return Ok(None) };
    let Some(placed) = canvas.place(taken.place)? else { return Ok(None) };
    Ok(drawing.picture(canvas, &placed, &taken)?.map(|picture| (placed, Source::Picture(picture))))
}

/// DrawBitmap の読み終えた引数。
struct Shown {
    bitmap: u32,
    place: Option<[Real; 4]>,
    opacity: Real,
    sampling: u32,
    source: Option<[Real; 4]>,
}

/// D2DERR_BITMAP_CANNOT_DRAW。
const CANNOT_BE_DRAWN: u32 = 0x8899_0021;

/// 読み終えた DrawBitmap を描く。
fn show(painting: &mut dyn Painting, this: u32, shown: Shown) -> Result<Answer, Halt> {
    let Shown { bitmap, place, opacity, sampling, source } = shown;
    if !ready(painting, this, Some(bitmap)).map_err(refused)? {
        return DONE;
    }
    let held = target(painting, this).map_err(refused)?;
    if sampling > LAST_SAMPLING {
        held.record(E_INVALIDARG);
        return DONE;
    }
    if held.place.bitmap() == Some(bitmap) {
        held.record(BOUND_AS_TARGET);
        return DONE;
    }
    if painting.undrawable(bitmap) {
        target(painting, this).map_err(refused)?.record(CANNOT_BE_DRAWN);
        return DONE;
    }
    if painting.pictured(bitmap).map_err(refused)?.0.format() == COVERAGE {
        target(painting, this).map_err(refused)?.record(UNSUPPORTED_FORMAT);
        return DONE;
    }
    paint(painting, this, |painting, canvas| {
        let (image, scale) = painting.pictured(bitmap)?;
        let drawing = Drawing { image: image.clone(), scale, opacity, linear: sampling == LAST_SAMPLING, opaque: false, extend: [Extend::Clamp; 2] };
        let planned = spread(canvas, drawing, place, source)?;
        Ok(planned.map(|(placed, source)| Step::Fill(placed, Box::new(source))).into_iter().collect())
    })
}

/// ID2D1RenderTarget::DrawBitmap。
///
/// # 契約
/// - 拒む: 描画先かビットマップでないか、測っていない使い方
/// - 後: 知らない引き方は EndDraw の E_INVALIDARG、描き先のビットマップは D2DERR_BITMAP_BOUND_AS_TARGET、A8 のビットマップは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT、CPU で読むビットマップは D2DERR_BITMAP_CANNOT_DRAW。他は絵を置く @test(sake::guests d2dmake1::the_default_host_matches_windows) @test(sake_d2d1_core::paints::tests::bitmaps_and_images_queue_steps) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub fn draw_bitmap(mut painter: Painter<'_>, (this, bitmap, place, opacity, sampling, source): (ComObject, ComObject, Va, Real, EnumNumber, Va)) -> Result<Answer, Halt> {
    let place = optional::<4>(&mut painter.guest, place)?;
    let source = optional::<4>(&mut painter.guest, source)?;
    show(painter.painting, this.0, Shown { bitmap: bitmap.0, place, opacity, sampling: sampling.0, source })
}

/// ID2D1DeviceContext::DrawBitmap。
///
/// # 契約
/// - 拒む: 線形より先の補間は、画素がちょうど重なる置き方の立方・異方・高品質の立方 (立方は濃さ 1) を除く。透視の行列。他は
///   [`draw_bitmap`] と同じ
/// - 後: [`draw_bitmap`] と同じ画素 @test(sake_d2d1_core::paints::tests::bitmaps_and_images_queue_steps) @test(sake::guests d2dbitmap1::the_default_host_matches_windows) @test(sake::guests d2dinterp::the_default_host_matches_windows)
pub fn draw_interpolated_bitmap(mut painter: Painter<'_>, (this, bitmap, place, opacity, mode, source, view): (ComObject, ComObject, Va, Real, EnumNumber, Va, Va)) -> Result<Answer, Halt> {
    let mut mode = mode;
    if mode.0 > LAST_SAMPLING {
        // 立方は、濃さが 1 より薄いと最も近い画素と 1 違う (guest/d2dinterp.c)。
        let measured = exact_when_aligned(mode.0) && (mode.0 != CUBIC || opacity.equals(Real::ONE));
        let drawn = measured && overlaps(&mut painter, (this, bitmap), [place, source])?;
        if !drawn {
            return Err(refused(D2d1Case::Interpolation));
        }
        mode = EnumNumber(0);
    }
    if view.get() != 0 {
        return Err(refused(D2d1Case::Perspective));
    }
    draw_bitmap(painter, (this, bitmap, place, opacity, mode, source))
}

/// 記録 `list` の塗りを、描画先 `this` にずれ `offset` で描く。
fn replay(painting: &mut dyn Painting, (this, list): (u32, u32), offset: Option<[Real; 2]>) -> Result<Answer, Halt> {
    let held = target(painting, this).map_err(refused)?;
    plain(held).map_err(refused)?;
    if held.queue.layered() {
        return Err(refused(D2d1Case::UnmeasuredList));
    }
    let taken = painting.list(list).ok_or_else(|| refused(D2d1Case::NotObject))?;
    if !taken.replayable() {
        target(painting, this).map_err(refused)?.record(WRONG_STATE);
        return DONE;
    }
    let commands = taken.commands.clone();
    let canvas = canvas_of(painting, this).map_err(refused)?;
    let made = steps(&commands, Replay { canvas, offset }).map_err(refused)?;
    queued(painting, this, made).map_err(refused)?;
    DONE
}

/// DrawBitmap の置く所 `place` と元の所 `source` で、ビットマップ `bitmap` の画素が描画先の画素にちょうど重なるか。
fn overlaps(painter: &mut Painter<'_>, (this, bitmap): (ComObject, ComObject), [place, source]: [Va; 2]) -> Result<bool, Halt> {
    let place = optional::<4>(&mut painter.guest, place)?;
    let source = optional::<4>(&mut painter.guest, source)?;
    let matrix = target(painter.painting, this.0).map_err(refused)?.canvas().matrix;
    let (image, scale) = painter.painting.pictured(bitmap.0).map_err(refused)?;
    let placement = Placement { matrix, scale, offset: [Real::ZERO; 2], rectangle: source, pixels: image.pixels() };
    Ok(one_to_one(placement, place))
}

/// ID2D1DeviceContext::DrawImage。
///
/// # 契約
/// - 拒む: 描画先かビットマップでないか、測っていない使い方
/// - 後: 範囲の外の番号は EndDraw の E_INVALIDARG、描き先のビットマップは D2DERR_BITMAP_BOUND_AS_TARGET。他は画素を重ね方の式で重ねる @test(sake_d2d1_core::paints::tests::bitmaps_and_images_queue_steps) @test(sake::guests d2dimage::the_default_host_matches_windows)
pub fn draw_image(mut painter: Painter<'_>, (this, image, offset, rectangle, interpolation, composite): (ComObject, ComObject, Va, Va, EnumNumber, EnumNumber)) -> Result<Answer, Halt> {
    let offset = optional::<2>(&mut painter.guest, offset)?;
    let rectangle = optional::<4>(&mut painter.guest, rectangle)?;
    let painting = painter.painting;
    if !ready(painting, this.0, Some(image.0)).map_err(refused)? {
        return DONE;
    }
    if painting.output(image.0).is_some() {
        if rectangle.is_some() || composite.0 != 0 || interpolation.0 > LAST_SAMPLING {
            return Err(refused(D2d1Case::UnmeasuredEffect));
        }
        return super::effects::draw(painting, (this.0, image.0), offset);
    }
    if painting.list(image.0).is_some() {
        // 記録は、元の所を渡さない SOURCE_OVER と、最も近い画素か線形の引き方を測った (guest/d2dlist.golden)。
        if rectangle.is_some() || composite.0 != 0 || interpolation.0 > LAST_SAMPLING {
            return Err(refused(D2d1Case::UnmeasuredList));
        }
        return replay(painting, (this.0, image.0), offset);
    }
    let how = match asked(Numbers { interpolation: interpolation.0, composite: composite.0 }) {
        Asked::Draw(how) => how,
        Asked::Invalid => {
            target(painting, this.0).map_err(refused)?.record(E_INVALIDARG);
            return DONE;
        }
        Asked::Interpolation => return Err(refused(D2d1Case::Interpolation)),
    };
    let held = target(painting, this.0).map_err(refused)?;
    if held.place.bitmap() == Some(image.0) {
        held.record(BOUND_AS_TARGET);
        return DONE;
    }
    let offset = offset.absent(Absent::Omitted, [Real::ZERO; 2]);
    let linear = match interpolation.0 {
        0 => Some(false),
        LAST_SAMPLING => Some(true),
        _ => None,
    };
    blit(painting, this.0, Call { image: image.0, offset, rectangle, how, linear })
}

/// 描くと決まった DrawImage。
struct Call {
    image: u32,
    offset: [Real; 2],
    rectangle: Option<[Real; 4]>,
    how: Composite,
    /// 最も近い画素 (偽) か線形 (真) の引き方。他は `None`。
    linear: Option<bool>,
}

/// 画素を重ねる命令を積む。
fn blit(painting: &mut dyn Painting, this: u32, call: Call) -> Result<Answer, Halt> {
    let held = target(painting, this).map_err(refused)?;
    let onto = Onto { layered: held.queue.layered(), order: held.format };
    paint(painting, this, |painting, canvas| Ok(vec![blitted(painting, canvas, onto, &call)?]))
}

/// 重ねる先の描画先。
#[derive(Clone, Copy)]
struct Onto {
    /// レイヤーを積んでいる。
    layered: bool,
    /// 画素の形式。
    order: Format,
}

/// 元の所 `rectangle` を渡した時の重ね方。BOUNDED_SOURCE_COPY は、元の所が無ければ SOURCE_COPY と同じに全てを置き換える
/// (guest/d2dcomposite.golden)。
const fn ranged(how: Composite, rectangle: Option<[Real; 4]>) -> Composite {
    match (how, rectangle) {
        (Composite::BoundedCopy, None) => Composite::SourceCopy,
        _ => how,
    }
}

/// 画素を重ねる命令。
fn blitted(painting: &dyn Painting, canvas: &Canvas, onto: Onto, call: &Call) -> Result<Step, D2d1Case> {
    let (image, scale) = painting.pictured(call.image)?;
    if image.format() != onto.order || onto.order.alpha != PREMULTIPLIED {
        return Err(D2d1Case::UnmeasuredOptions);
    }
    if !ranged(call.how, call.rectangle).bounded() && (onto.layered || canvas.area != Area::whole(canvas.pixels.into())) {
        return Err(D2d1Case::UnmeasuredOptions);
    }
    let placement = Placement { matrix: canvas.matrix, scale, offset: call.offset, rectangle: call.rectangle, pixels: image.pixels() };
    let (image, placed) = match aligned(placement) {
        Some(placed) => (image.clone(), placed),
        None => resampled(image, placement, call)?,
    };
    Ok(Step::Blit(Box::new(Blit { image, origin: placed.origin, part: placed.part, composite: ranged(call.how, call.rectangle), area: canvas.area })))
}

/// 画素に重ならない位置の DrawImage の画。96 点で変換の無い描き先に、元の所を渡さず、最も近い画素か線形で引き、
/// SOURCE_OVER、SOURCE_IN、SOURCE_COPY で重ねるものを測った (guest/d2dfraction.golden)。
fn resampled(image: &Image, placement: Placement, call: &Call) -> Result<(Image, Aligned), D2d1Case> {
    let measured = placement.rectangle.is_none() && placement.matrix == IDENTITY && placement.scale.iter().all(|scale| scale.equals(Real::ONE)) && matches!(call.how, Composite::Over | Composite::SourceIn | Composite::SourceCopy);
    let linear = call.linear.filter(|_| measured).ok_or(D2d1Case::UnmeasuredOptions)?;
    let Between { image, origin } = between(image, placement.offset, linear).ok_or(D2d1Case::UnmeasuredOptions)?;
    let [width, height] = image.pixels().map(u32::cast_signed);
    Ok((image, Aligned { origin, part: [0, 0, width, height] }))
}

/// ID2D1RenderTarget::PopLayer。
///
/// # 契約
/// - 拒む: 描画先でなければ `NotObject`
/// - 後: 描いている間で、レイヤーを積んでいれば、一番内側を外す @test(sake_d2d1_core::paints::tests::bitmaps_and_images_queue_steps) @test(sake::guests d2dlayer::the_default_host_matches_windows)
pub fn pop_layer(painter: Painter<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    if ready(painter.painting, this.0, None).map_err(refused)? {
        let held = target(painter.painting, this.0).map_err(refused)?;
        if held.scene.pop_layer(held.state.tags) {
            held.add(Step::PopLayer).map_err(refused)?;
        }
    }
    DONE
}
