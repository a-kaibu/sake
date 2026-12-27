//! `GdipDrawImage`・`GdipDrawImageI`・`GdipDrawImageRect`・`GdipDrawImageRectI`。
//!
//! 絵の画素を、塗りと同じ描き込み (合成の仕方・切り抜き・描く先の色の並び) で置く。位置と大きさが整数の、拡大縮小なしと、最近傍と双線形の拡大縮小を扱う
//! (guest/gdipdi.golden・gdipdk.golden・gdipdl.golden)。

use std::ops::Range;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, Extent, GpGraphics, GpImage};
use sake::win::ctx::Ctx;
use sake::win::env::abi::Batch;
use sake_cpu::exec::MemFault;
use sake_gdiplus_rules::paint::area::{ROUGH, reach};
use sake_gdiplus_rules::paint::mix::{low_word, recast};
use sake_gdiplus_rules::paint::sample::{Blend, Pair, Span, Stretched, whole_rect};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::spot::pixel;
use sake_vector::real::Real;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::graphics::{Graphics, Target};
use crate::image::sheet::{self, Placed as _, Plane};
use crate::objects;
use crate::paint::ink::Ink;
use crate::paint::{canvas_of, cover_ink};
use crate::status::{Answer, Status};

/// 絵を描く関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipDrawImage", draw_image),
    api!(Gdiplus, "GdipDrawImageI", draw_image_i),
    api!(Gdiplus, "GdipDrawImageRect", draw_image_rect),
    api!(Gdiplus, "GdipDrawImageRectI", draw_image_rect_i),
];

/// 最近傍の補間 (`InterpolationModeNearestNeighbor`)。
const NEAREST: u32 = 5;

/// 双線形の補間 (`InterpolationModeBilinear`。既定と low quality もこの番号になる)。
const BILINEAR: u32 = 3;

/// 元の画素の拾い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sampling {
    /// 一番近い画素を写す。
    Nearest,
    /// 囲む四つの画素を混ぜる。
    Bilinear,
}

/// 整数の位置に、伸び縮みさせて置く絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Placed {
    /// 元の画素。
    plane: Plane,
    /// 横の対応。
    across: Span,
    /// 縦の対応。
    down: Span,
    /// 画素の拾い方。
    sampling: Sampling,
}

impl Placed {
    /// 元の行 `index` のバイト。絵の外の行は空。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, Option<u32>) -> Result<Vec<u8>, MemFault>)]
    fn row(&self, memory: &mut Batch<'_, '_>, index: Option<u32>) -> Result<Vec<u8>, MemFault> {
        let Some(index) = index.filter(|index| *index < self.plane.height) else { return Ok(Vec::new()) };
        let mut bytes = vec![0; self.plane.span(self.plane.width)];
        let (at, _) = self.plane.place(0, index);
        memory.read(at, &mut bytes)?;
        Ok(bytes)
    }

    /// 行のバイト `row` の画素 `column` の、不透明度を掛けた色。絵の外は 0。
    fn color(&self, row: &[u8], column: Option<u32>) -> u32 {
        match column.filter(|column| *column < self.plane.width).and_then(|column| pixel(self.plane.format, row, column)) {
            Some(value) => low_word(recast(self.plane.format, PixelFormat::Pargb32, value)),
            None => 0,
        }
    }

    /// 行 `y` の画素 `columns` の、不透明度を掛けた色。絵の外は 0。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、拾い方どおりの色 @test(sake::guests gdipdk::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, u32, Range<u32>) -> Result<Vec<u32>, MemFault>)]
    pub(super) fn line(&self, memory: &mut Batch<'_, '_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, MemFault> {
        match self.sampling {
            Sampling::Nearest => {
                let row = self.row(memory, self.down.nearest(y))?;
                Ok(columns.map(|x| self.color(&row, self.across.nearest(x))).collect())
            }
            Sampling::Bilinear => {
                let Some(down) = self.down.blend(y) else { return Ok(columns.map(|_| 0).collect()) };
                let [above, below] = neighbors(down);
                let rows = [self.row(memory, above)?, self.row(memory, below)?];
                let mixed = |across: Blend| {
                    let [first, next] = rows.each_ref().map(|row| {
                        let [first, next] = neighbors(across).map(|column| self.color(row, column));
                        across.mix(Pair { first, next })
                    });
                    down.mix(Pair { first, next })
                };
                Ok(columns
                    .map(|x| match self.across.blend(x) {
                        Some(across) => mixed(across),
                        None => 0,
                    })
                    .collect())
            }
        }
    }
}

/// 混ぜる二つの画素の番号。0 より前は `None`。
fn neighbors(blend: Blend) -> [Option<u32>; 2] {
    [Some(blend.first), blend.first.checked_add(1)].map(|at| at.and_then(|at| u32::try_from(at).ok()))
}

/// 絵を置く位置と大きさ。大きさが無ければ絵の大きさ。
type Place = (Real, Real, Option<(Real, Real)>);

/// 描く先 `graphics` に絵 `image` を置く。
///
/// # 契約
/// - 拒む: 整数でないか負の位置と大きさなら `ImageShape`、大きさの無いファイルの絵なら `ImageDpi`、描く先が DC かウィンドウなら `PaintedDevice`、
///   光の強さで混ぜるなら `DrawnGamma`、変換か長さの単位で画素が 1 でなければ `TransformedDrawing`、双三次や高品質の拡大縮小なら `ImageSampling`、
///   番号の絵や 48・64・555 の色の絵か、描く先と同じ絵なら `ImageSource`
/// - 後: 描く先か絵が NULL なら InvalidParameter、絵を貸し出していれば ObjectBusy。大きさが 0 なら何も描かず Ok @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), (Real, Real, Option<(Real, Real)>)) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, image): (u32, u32), (x, y, size): Place) -> Result<Reply, End> {
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held,
        Err(status) => return Ok(status.reply()),
    };
    let (plane, busy, loaded) = match sheet::held_sheet(ctx, api, image)? {
        Ok(sheet) => (sheet.plane, sheet.loan.map(|_| sheet.busy), sheet.source.is_some()),
        Err(status) => return Ok(status.reply()),
    };
    let (width, height) = match size {
        Some(size) => size,
        None if loaded => return Err(unsupported(api, GdiplusCase::ImageDpi)),
        None => (Real::from_int(plane.width.cast_signed()), Real::from_int(plane.height.cast_signed())),
    };
    let Some([left, top, width, height]) = whole_rect([x, y, width, height]) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
    let (Ok(wide), Ok(tall)) = (u32::try_from(width), u32::try_from(height)) else { return Err(unsupported(api, GdiplusCase::ImageShape)) };
    if wide == 0 || tall == 0 {
        return Ok(Status::Ok.reply());
    }
    if let Some(busy) = busy {
        return Ok(busy.reply());
    }
    match held.target {
        Target::Image(target) if target == image => return Err(unsupported(api, GdiplusCase::ImageSource)),
        Target::Image(_) => {}
        Target::Dc(_) | Target::Window(_) => return Err(unsupported(api, GdiplusCase::PaintedDevice)),
    }
    let canvas = match canvas_of(ctx, api, &held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(status.reply()),
    };
    if matches!(held.quality, 2 | 3) {
        return Err(unsupported(api, GdiplusCase::DrawnGamma));
    }
    if !held.placing().is_identity() || !held.page.dots().equals(Real::ONE) {
        return Err(unsupported(api, GdiplusCase::TransformedDrawing));
    }
    let across = Stretched { source: plane.width, dest: wide };
    let down = Stretched { source: plane.height, dest: tall };
    // 同じ大きさなら、どの指定でも画素をそのまま写す。
    let sampling = match held.interpolation {
        _ if !across.scales() && !down.scales() => Sampling::Nearest,
        NEAREST => Sampling::Nearest,
        BILINEAR => Sampling::Bilinear,
        _ => return Err(unsupported(api, GdiplusCase::ImageSampling)),
    };
    if !matches!(plane.format, PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Rgb32 | PixelFormat::Rgb24 | PixelFormat::Rgb565 | PixelFormat::Argb1555) {
        return Err(unsupported(api, GdiplusCase::ImageSource));
    }
    let area = reach([left, top, width, height].map(Real::from_int), ROUGH, canvas.size);
    let ink = Ink::Image(Placed { plane, across: Span { corner: left, stretched: across }, down: Span { corner: top, stretched: down }, sampling });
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
    draw(ctx, "GdipDrawImage", (graphics.0, image.0), (x, y, None))
}

/// `GdipDrawImageI(描く先, 絵, x, y)`。
///
/// # 契約
/// - 後: [`draw`] の、絵の大きさのままの答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord)) -> Result<Reply, End>)]
fn draw_image_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y): (GpGraphics, GpImage, Coord, Coord)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImageI", (graphics.0, image.0), (Real::from_int(x.0), Real::from_int(y.0), None))
}

/// `GdipDrawImageRect(描く先, 絵, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 後: [`draw`] の答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn draw_image_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y, width, height): (GpGraphics, GpImage, Real, Real, Real, Real)) -> Result<Reply, End> {
    draw(ctx, "GdipDrawImageRect", (graphics.0, image.0), (x, y, Some((width, height))))
}

/// `GdipDrawImageRectI(描く先, 絵, x, y, 幅, 高さ)`。
///
/// # 契約
/// - 後: [`draw`] の答え @test(sake::guests gdipdi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpImage, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn draw_image_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, image, x, y, width, height): (GpGraphics, GpImage, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    let size = (Real::from_int(width.0), Real::from_int(height.0));
    draw(ctx, "GdipDrawImageRectI", (graphics.0, image.0), (Real::from_int(x.0), Real::from_int(y.0), Some(size)))
}
