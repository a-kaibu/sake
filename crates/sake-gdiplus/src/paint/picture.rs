//! `GdipDrawImage`・`GdipDrawImageI`・`GdipDrawImageRect`・`GdipDrawImageRectI`・`GdipDrawImageRectRect`・`GdipDrawImageRectRectI`。
//!
//! 絵の画素を、塗りと同じ描き込み (合成の仕方・切り抜き・描く先の色の並び) で置く。指定する位置と大きさが整数の、拡大縮小なしと、最近傍と双線形の拡大縮小を、
//! 移動と拡大の変換の下でも扱い、回転や傾きや反転の下では元の絵の全体を色を変えずに置く (guest/gdipdi.golden・gdipdk.golden・gdipdl.golden・gdiprr.golden・gdipia.golden・gdipxf.golden・gdiprt.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, EnumNumber, Extent, GpAttributes, GpGraphics, GpImage};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::paint::wrap::Wrap;
use sake_gdiplus_rules::paint::area::{ROUGH, reach};
use sake_gdiplus_rules::paint::stretch::Kernel;
use sake_gdiplus_rules::paint::sample::{Boxed, Span, Taken, covered, laid, whole_rect};
use sake_gdiplus_rules::paint::turned::{Setting, Tilted};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

mod placed;
mod smooth;

pub(super) use placed::Placed;
use placed::{Laying, Sampling};
use smooth::{Frame, onto_pixels, smooth};

use crate::Gdiplus;
use crate::attributes::{Adjust, Attributes};
use crate::cases::GdiplusCase;
use crate::graphics::{Graphics, Target};
use crate::image::sheet;
use crate::objects;
use crate::paint::ink::Ink;
use crate::paint::{canvas_of, cover_ink};
use crate::status::{Answer, Status};

/// 絵を描く関数。
pub static APIS: [Api; 6] = [
    api!(Gdiplus, "GdipDrawImage", draw_image),
    api!(Gdiplus, "GdipDrawImageI", draw_image_i),
    api!(Gdiplus, "GdipDrawImageRect", draw_image_rect),
    api!(Gdiplus, "GdipDrawImageRectI", draw_image_rect_i),
    api!(Gdiplus, "GdipDrawImageRectRect", draw_image_rect_rect),
    api!(Gdiplus, "GdipDrawImageRectRectI", draw_image_rect_rect_i),
];

/// 画素を単位にする長さの単位 (`UnitPixel`)。
const PIXEL_UNIT: u32 = 2;

/// 最近傍の補間 (`InterpolationModeNearestNeighbor`)。
const NEAREST: u32 = 5;

/// 双線形の補間 (`InterpolationModeBilinear`。既定と low quality もこの番号になる)。
const BILINEAR: u32 = 3;

/// 双三次の補間 (`InterpolationModeBicubic`)。
const BICUBIC: u32 = 4;
const HQ_BILINEAR: u32 = 6;
const HQ_BICUBIC: u32 = 7;

/// 絵を置く位置と大きさと、元の範囲。大きさが無ければ絵の大きさ、元の範囲が無ければ絵の全体。
#[derive(Clone, Copy, Debug)]
struct Place {
    /// 描く先の始まり。
    at: (Real, Real),
    /// 描く大きさ。
    size: Option<(Real, Real)>,
    /// 元の範囲 (x, y, 幅, 高さ)。
    part: Option<[Real; 4]>,
    /// 元の画素の色の変え方。
    adjust: Option<Adjust>,
}

/// 描く先 `graphics` に絵 `image` を置く。
///
/// # 契約
/// - 拒む: 整数でないか負の大きさや、整数でない位置と元の範囲や、大きさの無い元の範囲なら `ImageShape`、大きさの無い指定で、絵か描く先の解像度が画面と違うか、ファイルの絵を変換して描くなら `ImageDpi`、描く先が [`canvas_of`] の拒む DC かウィンドウなら `PaintedDevice`、
///   光の強さで混ぜるなら `DrawnGamma`、回転や傾きや反転の変換で元の範囲や色の変え方を指定するか、長さの単位で画素が 1 でなければ `TransformedDrawing`、双三次や高品質の拡大縮小なら `ImageSampling`、
///   番号の絵や 48・64・555 の色の絵か、描く先と同じ絵なら `ImageSource`
/// - 後: 描く先か絵が NULL なら InvalidParameter、絵を貸し出していれば ObjectBusy。大きさが 0 なら何も描かず Ok @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), Place) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, image): (u32, u32), Place { at: (x, y), size, part, adjust }: Place) -> Result<Reply, End> {
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held,
        Err(status) => return Ok(status.reply()),
    };
    let (plane, busy, loaded, resized, colors) = match sheet::held_sheet(ctx, api, image)? {
        Ok(sheet) => (sheet.plane, sheet.loan.map(|_| sheet.busy), sheet.source.is_some(), sheet.resized, if sheet.plane.format.indexed() { sheet.palette.colors.clone() } else { Vec::new() }),
        Err(status) => return Ok(status.reply()),
    };
    let (width, height) = match size {
        Some(size) => size,
        // 大きさを省くと解像度で大きさが決まる。画素の数のままになる解像度の絵を、恒等の変換で描く形だけを測った。
        None if resized || loaded && !held.placing().is_identity() => return Err(unsupported(api, GdiplusCase::ImageDpi)),
        None => (Real::from_int(plane.width.cast_signed()), Real::from_int(plane.height.cast_signed())),
    };
    let Some([left, top, width, height]) = whole_rect([x, y, width, height]) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
    let (Ok(wide), Ok(tall)) = (u32::try_from(width), u32::try_from(height)) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
    let (origin, extent) = match part {
        Some(part) => {
            let Some([left, top, width, height]) = whole_rect(part) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
            let (Ok(width @ 1..), Ok(height @ 1..)) = (u32::try_from(width), u32::try_from(height)) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
            ([left, top], [width, height])
        }
        None => ([0, 0], [plane.width, plane.height]),
    };
    if wide == 0 || tall == 0 {
        return Ok(Status::Ok.reply());
    }
    if let Some(busy) = busy {
        return Ok(busy.reply());
    }
    if held.target == Target::Image(image) {
        return Err(unsupported(api, GdiplusCase::ImageSource));
    }
    if size.is_none() {
        // 描く先の絵の解像度でも大きさが変わる。
        if let Target::Image(onto) = held.target {
            match sheet::held_sheet(ctx, api, onto)? {
                Ok(sheet) if sheet.resized => return Err(unsupported(api, GdiplusCase::ImageDpi)),
                Ok(_) => {}
                Err(status) => return Ok(status.reply()),
            }
        }
    }
    let canvas = match canvas_of(ctx, api, &held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(status.reply()),
    };
    if matches!(held.quality, 2 | 3) {
        return Err(unsupported(api, GdiplusCase::DrawnGamma));
    }
    if !held.page.dots().equals(Real::ONE) {
        return Err(unsupported(api, GdiplusCase::TransformedDrawing));
    }
    let dest = Boxed { x: left, y: top, width, height };
    let straight = laid(&held.placing(), dest);
    let spans = match straight {
        Some([along, upright]) => {
            let across = Span::new(along, Taken { origin: origin[0], length: extent[0] });
            let down = Span::new(upright, Taken { origin: origin[1], length: extent[1] });
            let (Some(across), Some(down)) = (across, down) else { return Err(unsupported(api, GdiplusCase::TransformedDrawing)) };
            Some((across, down))
        }
        // 回転や傾きや反転は、元の範囲の指定と色の変え方の無いものだけを描く。
        None if part.is_none() && adjust.is_none() => None,
        None => return Err(unsupported(api, GdiplusCase::TransformedDrawing)),
    };
    // 双三次と高品質の補間は、変換後の位置と大きさが整数で、色の行列とキーの無い形を測った。
    let device = straight.and_then(onto_pixels);
    let whole = origin == [0, 0] && extent == [plane.width, plane.height];
    // 変換があるときは、絵の全体を指定なしで描く形だけを測った。
    let plain = device.is_some() && (held.placing().is_identity() || whole && adjust.is_none()) && adjust.is_none_or(|adjust| adjust.only_wraps());
    let wrap = adjust.and_then(|adjust| adjust.wrap());
    // 同じ大きさで整数の位置なら、どの指定でも画素をそのまま写す。
    let sampling = match held.interpolation {
        _ if spans.is_some_and(|(across, down)| across.copies() && down.copies()) => Sampling::Nearest,
        NEAREST => Sampling::Nearest,
        BILINEAR => Sampling::Bilinear,
        BICUBIC if plain => Sampling::Cubic,
        // 高品質の補間の Clamp は、外の色の混ぜ方が分かっていない。
        HQ_BILINEAR if plain && wrap.and_then(Wrap::outside).is_none() => Sampling::Stretched(Kernel::Tent),
        HQ_BICUBIC if plain && wrap.and_then(Wrap::outside).is_none() => Sampling::Stretched(Kernel::Cubic),
        _ => return Err(unsupported(api, GdiplusCase::ImageSampling)),
    };
    if !matches!(plane.format, PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Rgb32 | PixelFormat::Rgb24 | PixelFormat::Rgb565 | PixelFormat::Argb1555 | PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8) {
        return Err(unsupported(api, GdiplusCase::ImageSource));
    }
    // 番号の色の絵に色の変え方を指定した形は測っていない。
    if plane.format.indexed() && adjust.is_some() { return Err(unsupported(api, GdiplusCase::ImageSource)); }
    // 最近傍の折り返しで元の範囲の外の行に出る形は、元の範囲が絵の全体のときだけ測れた規則に合う。
    let folds = adjust.is_some_and(|adjust| adjust.wrap().is_some());
    if folds && sampling == Sampling::Nearest && !whole && spans.is_some_and(|(_, down)| down.strays()) {
        return Err(unsupported(api, GdiplusCase::ImageSampling));
    }
    let (picture, origin) = (Size { width: plane.width, height: plane.height }, Point { x: origin[0], y: origin[1] });
    let frame = Frame { dest: device.absent(Absent::Omitted, dest), picture, origin, extent: Size { width: extent[0], height: extent[1] }, wrap };
    let (laying, area) = if matches!(sampling, Sampling::Cubic | Sampling::Stretched(_)) {
        let Some(laying) = smooth(sampling, frame) else { return Err(unsupported(api, GdiplusCase::ImageSampling)) };
        (laying, reach([frame.dest.x, frame.dest.y, frame.dest.width, frame.dest.height].map(Real::from_int), ROUGH, canvas.size))
    } else if let Some((across, down)) = spans {
        let Some(Boxed { x: left, y: top, width: wide, height: tall }) = covered(across, down) else { return Err(unsupported(api, GdiplusCase::TransformedDrawing)) };
        if wide <= 0 || tall <= 0 {
            return Ok(Status::Ok.reply());
        }
        (Laying::Straight { across, down }, reach([left, top, wide, tall].map(Real::from_int), ROUGH, canvas.size))
    } else {
        let source = Size { width: plane.width, height: plane.height };
        let Some(tilted) = Tilted::new(&held.placing(), Setting { dest, source }) else { return Err(unsupported(api, GdiplusCase::TransformedDrawing)) };
        let area = tilted.reach(canvas.size);
        (Laying::Tilted { tilted: Box::new(tilted), width: canvas.size.width }, area)
    };
    let ink = Ink::Image(Placed { plane, colors, laying, sampling, adjust: adjust.map(Box::new) });
    Ok(match cover_ink(ctx, api, &canvas, &ink, area)? {
        Ok(status) => status.reply(),
        Err(raised) => raised,
    })
}

/// `GdipDrawImage(描く先, 絵, x, y)`。
///
/// # 契約
/// - 後: [`draw`] の、絵の大きさのままの答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real)) -> Result<Reply, End>)]
fn draw_image(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y): (GpGraphics, GpImage, Real, Real)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImage", (graphics.0, image.0), Place { at: (x, y), size: None, part: None, adjust: None })
}

/// `GdipDrawImageI(描く先, 絵, x, y)`。
///
/// # 契約
/// - 後: [`draw`] の、絵の大きさのままの答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord)) -> Result<Reply, End>)]
fn draw_image_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y): (GpGraphics, GpImage, Coord, Coord)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImageI", (graphics.0, image.0), Place { at: (Real::from_int(x.0), Real::from_int(y.0)), size: None, part: None, adjust: None })
}

/// `GdipDrawImageRect(描く先, 絵, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 後: [`draw`] の答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn draw_image_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y, width, height): (GpGraphics, GpImage, Real, Real, Real, Real)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImageRect", (graphics.0, image.0), Place { at: (x, y), size: Some((width, height)), part: None, adjust: None })
}

/// `GdipDrawImageRectI(描く先, 絵, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 後: [`draw`] の答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn draw_image_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y, width, height): (GpGraphics, GpImage, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    let size = (Real::from_int(width.0), Real::from_int(height.0));
    draw(ctx, "GdipDrawImageRectI", (graphics.0, image.0), Place { at: (Real::from_int(x.0), Real::from_int(y.0)), size: Some(size), part: None, adjust: None })
}

/// 元の範囲を指定する呼び出しの、単位と属性と打ち切りの関数。
#[derive(Clone, Copy, Debug)]
struct Options {
    /// 元の範囲の長さの単位。
    unit: u32,
    /// `ImageAttributes`。
    attributes: u32,
    /// 描画の打ち切りを聞く関数。
    callback: Va,
}

/// 元の範囲を指定する呼び出し。単位が画素で、打ち切りの関数の無いものを描く。
///
/// # 契約
/// - 拒む: 画素でない単位なら `ImageUnit`、打ち切りの関数があれば `ImageCallback`、[`objects::held_object`] の拒むもの
/// - 後: [`draw`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows) @test(sake::guests gdipia::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), Place, Options) -> Result<Reply, End>)]
fn draw_part(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, ids: (u32, u32), place: Place, options: Options) -> Result<Reply, End> {
    if options.unit != PIXEL_UNIT {
        return Err(unsupported(api, GdiplusCase::ImageUnit));
    }
    if options.callback.get() != 0 {
        return Err(unsupported(api, GdiplusCase::ImageCallback));
    }
    let adjust = if options.attributes == 0 {
        None
    } else {
        match objects::held_object::<Attributes>(ctx, api, options.attributes)? {
            Ok(held) => held.for_bitmap(),
            Err(status) => return Ok(status.reply()),
        }
    };
    draw(ctx, api, ids, Place { adjust, ..place })
}

/// `GdipDrawImageRectRect(描く先, 絵, 描く先の x, y, 幅, 高さ, 元の x, y, 幅, 高さ, 単位, 属性, 打ち切りの関数, その引数)`。
///
/// # 契約
/// - 後: [`draw_part`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real, Real, Real, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va)) -> Result<Reply, End>)]
fn draw_image_rect_rect(
    ctx: &mut Ctx<'_, '_, Gdiplus>,
    (graphics, image, x, y, width, height, left, top, wide, tall, unit, attributes, callback, _): (GpGraphics, GpImage, Real, Real, Real, Real, Real, Real, Real, Real, EnumNumber, GpAttributes, Va, Va),
) -> Result<Reply, End> {
    let place = Place { at: (x, y), size: Some((width, height)), part: Some([left, top, wide, tall]), adjust: None };
    draw_part(ctx, "GdipDrawImageRectRect", (graphics.0, image.0), place, Options { unit: unit.0, attributes: attributes.0, callback })
}

/// `GdipDrawImageRectRectI`。[`draw_image_rect_rect`] の整数の引数の版。
///
/// # 契約
/// - 後: [`draw_part`] の答え @test(sake::guests gdiprr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va)) -> Result<Reply, End>)]
fn draw_image_rect_rect_i(
    ctx: &mut Ctx<'_, '_, Gdiplus>,
    (graphics, image, x, y, width, height, left, top, wide, tall, unit, attributes, callback, _): (GpGraphics, GpImage, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, EnumNumber, GpAttributes, Va, Va),
) -> Result<Reply, End> {
    let size = (Real::from_int(width.0), Real::from_int(height.0));
    let part = [left.0, top.0, wide.0, tall.0].map(Real::from_int);
    let place = Place { at: (Real::from_int(x.0), Real::from_int(y.0)), size: Some(size), part: Some(part), adjust: None };
    draw_part(ctx, "GdipDrawImageRectRectI", (graphics.0, image.0), place, Options { unit: unit.0, attributes: attributes.0, callback })
}
