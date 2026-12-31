//! `GdipDrawImage` の仲間の 10 個の呼び出し。
//!
//! `GdipDrawImage`・`GdipDrawImageI`・`GdipDrawImageRect`・`GdipDrawImageRectI`・`GdipDrawImageRectRect`・`GdipDrawImageRectRectI`・`GdipDrawImagePoints`・`GdipDrawImagePointsI`・
//! `GdipDrawImagePointsRect`・`GdipDrawImagePointsRectI`。

use sake_gdiplus_rules::paint::unit::{PIXEL, Source, source_pixels};
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::paint::slant;
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, EnumNumber, Extent, GpAttributes, GpGraphics, GpImage};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Place, draw, resolution_of};
use crate::cases::GdiplusCase;
use crate::objects::{held, rows, whole};
use crate::paint::calls::{Order, drawing};
use crate::paint::{Drawn, State};

/// 元の範囲を指定する呼び出しの、単位と属性と打ち切りの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Options {
    /// 元の範囲の長さの単位。
    unit: u32,
    /// `ImageAttributes`。
    attributes: u32,
    /// 描画の打ち切りを聞く関数の番地。
    callback: u32,
}

/// 元の範囲の指定の無い呼び出しの指定。
const WHOLE_IMAGE: Options = Options { unit: PIXEL, attributes: 0, callback: 0 };

/// 描く先の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 始まりと、指定するなら大きさ。
    Upright {
        /// 始まり。
        at: (Real, Real),
        /// 大きさ。
        size: Option<(Real, Real)>,
    },
    /// 始まりだけを指定し、大きさは元の範囲の画素の数。
    Natural {
        /// 始まり。
        at: (Real, Real),
    },
    /// 長方形でない平行四辺形。
    Slant(slant::Slant),
}

/// 絵を置く呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// 描く先。
    graphics: u32,
    /// 絵。
    image: u32,
    /// 描く先の形。
    shape: Shape,
    /// 元の範囲 (x, y, 幅, 高さ)。無ければ絵の全体。
    part: Option<[Real; 4]>,
    /// 単位と属性と打ち切りの関数。
    options: Options,
}

impl Picture {
    /// 単位が画素で、打ち切りの関数の無いものを描く。
    pub(crate) fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        let Picture { graphics, image, shape, part, options } = *self;
        // 長さの単位は画面の解像度の絵の、画素に割り切れる範囲を読む。
        let part = match part {
            Some(part) => match source_pixels(options.unit, part) {
                Source::Pixels(pixels) => Some(pixels),
                Source::Invalid => return Ok(Drawn::Done(Status::InvalidParameter)),
                Source::Uneven => return Err(Halt::Refused(GdiplusCase::ImageUnit.into())),
            },
            None => None,
        };
        if options.callback != 0 {
            return Err(Halt::Refused(GdiplusCase::ImageCallback.into()));
        }
        let adjust = if options.attributes == 0 {
            None
        } else {
            match held(state.attributes, options.attributes)? {
                Ok(found) => found.for_bitmap(),
                Err(status) => return Ok(Drawn::Done(status)),
            }
        };
        let place = match shape {
            Shape::Upright { at, size } => Place { at, size, part, adjust, slant: None, lengths: options.unit != PIXEL },
            Shape::Natural { at } => {
                // 画面と違う解像度の絵の大きさは、解像度の比で変わる (guest/gdippr.golden)。
                match resolution_of(state.image.images, state.image.sheets, image)? {
                    Ok(resolution) if !resolution.is_screen() => return Err(Halt::Refused(GdiplusCase::ImageDpi.into())),
                    Ok(_) => {}
                    Err(status) => return Ok(Drawn::Done(status)),
                }
                let size = part.map(|[_, _, width, height]| (width, height));
                Place { at, size, part, adjust, slant: None, lengths: options.unit != PIXEL }
            }
            Shape::Slant(slant) => Place { at: (Real::ZERO, Real::ZERO), size: None, part, adjust, slant: Some(slant), lengths: options.unit != PIXEL },
        };
        draw(state, (graphics, image), place)
    }
}

/// 長方形の指定の呼び出し。
const fn upright((graphics, image): (GpGraphics, GpImage), at: (Real, Real), size: Option<(Real, Real)>) -> Order {
    Order::Picture(Picture { graphics: graphics.0, image: image.0, shape: Shape::Upright { at, size }, part: None, options: WHOLE_IMAGE })
}

/// ゲストの点の並び。
#[derive(Clone, Copy)]
struct PointList {
    /// 並びの番地。
    at: Va,
    /// 点の数。
    count: i32,
    /// 点の数の読み方。
    real: fn(u32) -> Real,
}

/// 平行四辺形の描く先の呼び出し。点は左上と右上と左下の 3 つ。軸に沿う長方形は、始まりと大きさの指定と同じに描く。
fn points(state: &mut State<'_>, (graphics, image): (GpGraphics, GpImage), PointList { at, count, real }: PointList, part: Option<[Real; 4]>, options: Options) -> Result<Result<Order, Status>, Halt> {
    if at.get() == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    if count != 3 {
        return Err(Halt::Refused(GdiplusCase::ImageShape.into()));
    }
    let corners: Vec<Point> = rows(&mut state.image.guest, at, 3)?.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) }).collect();
    let Ok(corners) = <[Point; 3]>::try_from(corners) else { return Err(Halt::Refused(GdiplusCase::ImageShape.into())) };
    let shape = match slant::Corners::of(corners) {
        slant::Corners::Upright([x, y, width, height]) => Shape::Upright { at: (x, y), size: Some((width, height)) },
        slant::Corners::Slant(slant) => Shape::Slant(slant),
    };
    Ok(Ok(Order::Picture(Picture { graphics: graphics.0, image: image.0, shape, part, options })))
}

drawing! {
    /// `GdipDrawImage(描く先, 絵, x, y)`。
    ///
    /// # 契約
    /// - 後: 絵の大きさのままで描いた答え @test(sake::guests gdipdi::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImage((GpGraphics, GpImage, Real, Real)) = |_, (graphics, image, x, y)| Ok(Ok(upright((graphics, image), (x, y), None)))
}

drawing! {
    /// `GdipDrawImageI(描く先, 絵, x, y)`。
    ///
    /// # 契約
    /// - 後: 絵の大きさのままで描いた答え @test(sake::guests gdipdi::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImageI((GpGraphics, GpImage, Coord, Coord)) = |_, (graphics, image, x, y)| Ok(Ok(upright((graphics, image), (Real::from_int(x.0), Real::from_int(y.0)), None)))
}

drawing! {
    /// `GdipDrawImageRect(描く先, 絵, x, y, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: その長方形に描いた答え @test(sake::guests gdipdi::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImageRect((GpGraphics, GpImage, Real, Real, Real, Real)) = |_, (graphics, image, x, y, width, height)| Ok(Ok(upright((graphics, image), (x, y), Some((width, height)))))
}

drawing! {
    /// `GdipDrawImageRectI(描く先, 絵, x, y, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: その長方形に描いた答え @test(sake::guests gdipdi::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImageRectI((GpGraphics, GpImage, Coord, Coord, Extent, Extent)) = |_, (graphics, image, x, y, width, height)| {
        Ok(Ok(upright((graphics, image), (Real::from_int(x.0), Real::from_int(y.0)), Some((Real::from_int(width.0), Real::from_int(height.0))))))
    }
}

drawing! {
    /// `GdipDrawImageRectRect(描く先, 絵, 描く先の x, y, 幅, 高さ, 元の x, y, 幅, 高さ, 単位, 属性, 打ち切りの関数, その引数)`。
    ///
    /// # 契約
    /// - 拒む: 画素に割り切れない長さの単位か、画面と違う解像度の絵への長さの単位なら `ImageUnit`、打ち切りの関数があれば `ImageCallback`
    /// - 後: 元の範囲を長方形に描いた答え @test(sake::guests gdiprr::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImageRectRect((GpGraphics, GpImage, Real, Real, Real, Real, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va)) = |_, (graphics, image, x, y, width, height, left, top, wide, tall, unit, attributes, callback, _)| {
        let options = Options { unit: unit.0, attributes: attributes.0, callback: callback.get() };
        Ok(Ok(Order::Picture(Picture { graphics: graphics.0, image: image.0, shape: Shape::Upright { at: (x, y), size: Some((width, height)) }, part: Some([left, top, wide, tall]), options })))
    }
}

drawing! {
    /// `GdipDrawImageRectRectI`。[`DrawImageRectRect`] の整数の引数の版。
    ///
    /// # 契約
    /// - 後: [`DrawImageRectRect`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImageRectRectI((GpGraphics, GpImage, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va)) = |_, (graphics, image, x, y, width, height, left, top, wide, tall, unit, attributes, callback, _)| {
        let shape = Shape::Upright { at: (Real::from_int(x.0), Real::from_int(y.0)), size: Some((Real::from_int(width.0), Real::from_int(height.0))) };
        let part = Some([left.0, top.0, wide.0, tall.0].map(Real::from_int));
        let options = Options { unit: unit.0, attributes: attributes.0, callback: callback.get() };
        Ok(Ok(Order::Picture(Picture { graphics: graphics.0, image: image.0, shape, part, options })))
    }
}

drawing! {
    /// `GdipDrawImagePoints(描く先, 絵, 点, 数)`。
    ///
    /// # 契約
    /// - 拒む: 点が 3 つでなければ `ImageShape`
    /// - 後: 点が NULL なら InvalidParameter、他は平行四辺形に描いた答え @test(sake::guests gdipnp::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImagePoints((GpGraphics, GpImage, Va, DataLength)) = |state, (graphics, image, at, count)| {
        points(state, (graphics, image), PointList { at, count: count.0.cast_signed(), real: Real::from_bits }, None, WHOLE_IMAGE)
    }
}

drawing! {
    /// `GdipDrawImagePointsI`。[`DrawImagePoints`] の整数の点の版。
    ///
    /// # 契約
    /// - 後: [`DrawImagePoints`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImagePointsI((GpGraphics, GpImage, Va, DataLength)) = |state, (graphics, image, at, count)| {
        points(state, (graphics, image), PointList { at, count: count.0.cast_signed(), real: whole }, None, WHOLE_IMAGE)
    }
}

drawing! {
    /// `GdipDrawImagePointsRect(描く先, 絵, 点, 数, 元の x, y, 幅, 高さ, 単位, 属性, 打ち切りの関数, その引数)`。
    ///
    /// # 契約
    /// - 後: 元の範囲を平行四辺形に描いた答え @test(sake::guests gdipnp::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImagePointsRect((GpGraphics, GpImage, Va, DataLength, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va)) = |state, (graphics, image, at, count, left, top, wide, tall, unit, attributes, callback, _)| {
        let options = Options { unit: unit.0, attributes: attributes.0, callback: callback.get() };
        points(state, (graphics, image), PointList { at, count: count.0.cast_signed(), real: Real::from_bits }, Some([left, top, wide, tall]), options)
    }
}

drawing! {
    /// `GdipDrawImagePointsRectI`。[`DrawImagePointsRect`] の整数の引数の版。
    ///
    /// # 契約
    /// - 後: [`DrawImagePointsRect`] の答え @test(sake::guests gdipnp::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::an_image_is_drawn_onto_an_image)
    DrawImagePointsRectI((GpGraphics, GpImage, Va, DataLength, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va)) = |state, (graphics, image, at, count, left, top, wide, tall, unit, attributes, callback, _)| {
        let options = Options { unit: unit.0, attributes: attributes.0, callback: callback.get() };
        let part = Some([left.0, top.0, wide.0, tall.0].map(Real::from_int));
        points(state, (graphics, image), PointList { at, count: count.0.cast_signed(), real: whole }, part, options)
    }
}

drawing! {
    /// `GdipDrawImagePointRect(描く先, 絵, x, y, 元の x, y, 幅, 高さ, 単位)`。
    ///
    /// # 契約
    /// - 拒む: [`DrawImageRectRect`] の拒むもの、画面と違う解像度の絵は `ImageDpi`
    /// - 後: 元の範囲の画素の数の大きさで描いた答え @test(sake::guests gdippr::the_default_host_matches_windows)
    DrawImagePointRect((GpGraphics, GpImage, Real, Real, Real, Real, Real, Real, EnumNumber)) = |_, (graphics, image, x, y, left, top, wide, tall, unit)| {
        let options = Options { unit: unit.0, attributes: 0, callback: 0 };
        Ok(Ok(Order::Picture(Picture { graphics: graphics.0, image: image.0, shape: Shape::Natural { at: (x, y) }, part: Some([left, top, wide, tall]), options })))
    }
}
