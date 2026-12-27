//! GDI+ の長方形の塗りと線の 3 個の関数。どれも最後のエラーを変えない (guest/gdipfill.golden、guest/gdipdraw.golden)。

mod ink;
pub(super) mod picture;
pub(super) mod print;

use sake_geom::Size;
use sake_gdiplus_rules::clip;
use crate::image::sheet::Placed as _;
use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use sake_cpu::exec::{Access, Cause, MemFault};
use sake::win::args::Hwnd;
use sake_gdi32::draw::Sheet;
use sake_gdi32::Hgdi;
use sake_gdiplus_rules::paint::lent::Copy32;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Number, Coord, Extent, GpBrush, GpGraphics, GpPen};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Batch};
use crate::Gdiplus;
use crate::brush::Brush;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::pixel::palette::Palette;
use crate::needs;
use crate::graphics::{Graphics, Target, Settings};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use crate::image::sheet::{self, Plane};
use crate::objects;
use sake_gdiplus_rules::paint::area::{Frame, Reach, everywhere, reach};
use sake_gdiplus_rules::paint::cover::{Cover, Line, Strip};
use crate::paint::ink::Ink;
use sake_gdiplus_rules::paint::brush::Samples;
use sake_gdiplus_rules::paint::mix::{Compose, Deep, Lay, Mixer, deep, lay_row, replace_row};
use sake_gdiplus_rules::paint::sixteen::{scatter_copy, scatter_row};
use sake_gdiplus_rules::stroke::{moved_ends, reached, stroke, turned};
use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::paint::row::{Scattered, Slot, Touched};
use crate::pen::Pen;
use sake_vector::real::Real;
use crate::status::{Answer, Status};

mod canvas;
mod cover;

pub(super) use canvas::{Store, surface_of};
use canvas::{Canvas, canvas_of, cleared, open, close};
use cover::{paint, cover_with, cover_ink};

/// 塗りと線の関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipDrawLineI", draw_line_i),
    api!(Gdiplus, "GdipFillRectangle", fill_rectangle),
    api!(Gdiplus, "GdipGraphicsClear", graphics_clear),
    api!(Gdiplus, "GdipFillRectangleI", fill_rectangle_i),
];

/// 絵への一つの塗り。
#[derive(Debug)]
struct Fill<'a> {
    /// 描く先の画素。
    plane: Plane,
    /// 塗る画素。
    cover: Option<Cover>,
    /// 筆の色。
    ink: &'a Ink,
    /// 光の強さに比例する値で混ぜるか。
    gamma: bool,
    /// 粗い色を散らす表の原点。
    scatter: [u32; 2],
    /// 下の画素との合わせ方。
    compose: Compose,
    /// 塗ってよい画素の [列, 行] の範囲。
    clip: [Range<u32>; 2],
}

impl Fill<'_> {
    /// 行 `y` の塗り `strip` の、画素ごとの色。
    ///
    /// # 契約
    /// - 拒む: [`Ink::row`] の拒むもの
    /// - 後: 筆の色を、一画素の `full` 個の標本のうち塗る数の割合で薄めた色 @test(sake::guests gdipfill::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, &Strip, u32, u32) -> Result<Vec<u32>, MemFault>)]
    fn colors(&self, memory: &mut Batch<'_, '_>, strip: &Strip, y: u32, full: u32) -> Result<Vec<u32>, MemFault> {
        if strip.counts.is_empty() {
            return Ok(Vec::new());
        }
        let [across, _] = &self.clip;
        let mut colors = strip.over(across, |shown| self.ink.row(memory, y, shown))?;
        for (color, count) in colors.iter_mut().zip(&strip.counts) {
            *color = Samples { count: *count, full }.share(*color);
        }
        Ok(colors)
    }

    /// 塗る。
    ///
    /// # 契約
    /// - 拒む: 絵か筆の画素に触れられなければ `MemFault`
    /// - 後: 塗る画素に筆の色を重ねる。番号と 16 ビットずつの色の絵は、塗らない画素も書き戻す @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
    fn run(&self, memory: &mut Batch<'_, '_>, store: &mut Store, mixer: &mut Mixer<'_>) -> Result<(), MemFault> {
        let depth = deep(self.plane.format);
        let whole = matches!(depth, Deep::Indexed | Deep::Wide);
        let (full, lines) = self.cover.as_ref().map(|cover| (cover.full(), cover.lines(self.plane.height))).absent(Absent::Empty, (1, 0..0));
        for y in if whole { 0..self.plane.height } else { lines } {
            let [across, down] = &self.clip;
            let strip = match &self.cover {
                Some(cover) if down.contains(&y) => cover.strip(Line { y, width: self.plane.width }).trimmed(across),
                Some(_) | None => Strip::default(),
            };
            let columns = strip.columns();
            let touched = if whole { 0..self.plane.width } else { columns.clone() };
            if touched.is_empty() {
                continue;
            }
            let colors = self.colors(memory, &strip, y, full)?;
            let (at, _) = self.plane.place(touched.start, y);
            let span = Touched(touched.clone());
            let count = span.count();
            let mut row = vec![0; self.plane.span(count)];
            store.read(memory, at, &mut row)?;
            let lay = Lay { format: self.plane.format, count, colors: &colors, first: span.before(columns.start) };
            if depth == Deep::Coarse && self.compose == Compose::Copy {
                scatter_copy(self.plane.format, &mut row, (&colors, &strip), Scattered { origin: self.scatter, column: columns.start, line: y });
            } else if depth == Deep::Coarse {
                let phase = Scattered { origin: self.scatter, column: columns.start, line: y };
                scatter_row(self.plane.format, self.gamma, &mut row, &colors, (at.get(), phase));
            } else if self.compose == Compose::Copy {
                replace_row(mixer, &mut row, lay, &strip.counts);
            } else {
                lay_row(mixer, &mut row, lay);
            }
            if store.bare() {
                for ([_, _, _, top], count) in row.as_chunks_mut::<4>().0.iter_mut().zip(&strip.counts) {
                    if *count > 0 {
                        *top = 0;
                    }
                }
            }
            store.write(memory, at, &row)?;
        }
        Ok(())
    }
}

/// 絵 `plane` の全ての画素を `mixer` に通して書き戻す。
///
/// # 契約
/// - 拒む: 画素に触れられなければ `MemFault`
/// - 後: どの画素も色を混ぜない [`lay_row`] の値 @test(sake::guests gdiptf::the_default_host_matches_windows)
fn remix(memory: &mut Batch<'_, '_>, (plane, store): (&Plane, &mut Store), mixer: &mut Mixer<'_>) -> Result<(), MemFault> {
    if plane.width == 0 {
        return Ok(());
    }
    for y in 0..plane.height {
        let (at, _) = plane.place(0, y);
        let count = Touched(0..plane.width).count();
        let mut row = vec![0; plane.span(count)];
        store.read(memory, at, &mut row)?;
        lay_row(mixer, &mut row, Lay { format: plane.format, count, colors: &[], first: 0 });
        store.write(memory, at, &row)?;
    }
    Ok(())
}

/// 描く画素の [列, 行] の範囲。無い向きは絞らない。
pub(super) type Clip = [Option<(i64, i64)>; 2];

/// 筆 `brush` で、描く先 `graphics` の長方形 (x, y, 幅, 高さ) を塗る。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] と [`paint`] の拒むもの
/// - 後: 描く先か筆が NULL なら InvalidParameter。長方形は長さの単位と倍率で画素に直し、[`reach`] の所を塗る [`paint`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32), [Real; 4]) -> Result<Reply, End>)]
fn fill(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (graphics, brush): (u32, u32), rect: [Real; 4]) -> Result<Reply, End> {
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held,
        Err(status) => return Ok(status.reply()),
    };
    let brush = match objects::held_object::<Brush>(ctx, api, brush)? {
        Ok(brush) => brush,
        Err(status) => return Ok(status.reply()),
    };
    let canvas = match canvas_of(ctx, api, &held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(status.reply()),
    };
    if !held.placing().is_identity() && !matches!(brush, Brush::Solid { .. }) {
        return Err(unsupported(api, GdiplusCase::TransformedDrawing));
    }
    let dots = held.page.dots();
    let world = held.placing();
    let place = if let Some(rect) = Matrix::placed(rect, &world) {
        reach(PerUnit(dots).scaled(rect), held.smoothing, canvas.size)
    } else {
        let [_, _, width, height] = rect;
        let corners = PerUnit(dots).corners(&world, rect);
        turned(corners, (width, height), held.smoothing).ok_or_else(|| unsupported(api, GdiplusCase::TransformedDrawing))?
    };
    let gdi_fill = matches!(brush, Brush::Solid { color } if color >> 24 == 0xff) && !matches!(held.smoothing, 4 | 5) && world.is_identity() && Compose::of(held.mode) == Compose::Over;
    paint(ctx, api, &Canvas { gdi_fill, ..canvas }, &brush, place)
}

/// `GdipGraphicsClear(描く先, 色)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] と [`paint`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。合成の仕方と変換と滑らかさによらず、切り抜きの中の全ての画素を色で置き換える [`paint`] の答え @test(sake::guests gdipmodeb::the_default_host_matches_windows) @test(sake::guests gdipmode::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
fn graphics_clear(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, color): (GpGraphics, Number)) -> Result<Reply, End> {
    const API: &str = "GdipGraphicsClear";
    let canvas = match cleared(ctx, API, graphics.0)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(status.reply()),
    };
    let mut settings = canvas.held;
    settings.mode = 1;
    let Size { width, height } = canvas.size;
    let place = everywhere(Size { width, height });
    paint(ctx, API, &Canvas { held: settings, ..canvas }, &Brush::Solid { color: color.0 }, place)
}

/// `GdipDrawLineI(描く先, ペン, 始めの x, 始めの y, 終わりの x, 終わりの y)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] と [`paint`] の拒むもの
/// - 後: 描く先かペンが NULL なら InvalidParameter。[`stroke`] の所をペンの色で塗る [`paint`] の答え @test(sake::guests gdipdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpPen, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
fn draw_line_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, pen, x1, y1, x2, y2): (GpGraphics, GpPen, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "GdipDrawLineI";
    let held = match objects::held_object::<Graphics>(ctx, API, graphics.0)? {
        Ok(held) => held,
        Err(status) => return Ok(status.reply()),
    };
    let pen = match objects::held_object::<Pen>(ctx, API, pen.0)? {
        Ok(pen) => pen,
        Err(status) => return Ok(status.reply()),
    };
    let canvas = match canvas_of(ctx, API, &held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(status.reply()),
    };
    // 縦横が同じ拡大の下の線は、端を移して太さを拡大したペンの線と同じ画素になる (guest/gdipzoom.golden)
    let Some((scale, shift)) = held.placing().uniform() else { return Err(unsupported(API, GdiplusCase::TransformedDrawing)) };
    let ends = moved_ends([(x1.0, y1.0), (x2.0, y2.0)], (scale, shift));
    let nib = pen.nib(held.page.dots()).magnified(scale);
    // 一画素のペンの線は、切り抜きの端を横切ると切らないときと違う画素になる (guest/gdipclip.c)
    if !canvas.held.seen().leaves_whole(reached(ends, nib, held.page.dots())) {
        return Err(unsupported(API, GdiplusCase::UnmeasuredClip));
    }
    let place = stroke(ends, nib, (held.page.dots(), held.smoothing), canvas.size);
    paint(ctx, API, &canvas, &Brush::Solid { color: pen.color() }, place)
}

/// `GdipFillRectangle(描く先, 筆, 左, 上, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`fill`] の拒むもの
/// - 後: [`fill`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpBrush, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn fill_rectangle(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, brush, x, y, width, height): (GpGraphics, GpBrush, Real, Real, Real, Real)) -> Result<Reply, End> {
    fill(ctx, "GdipFillRectangle", (graphics.0, brush.0), [x, y, width, height])
}

/// `GdipFillRectangleI(描く先, 筆, 左, 上, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`fill`] の拒むもの
/// - 後: 四つの値を単精度の数に直した [`fill`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpBrush, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn fill_rectangle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, brush, x, y, width, height): (GpGraphics, GpBrush, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    fill(ctx, "GdipFillRectangleI", (graphics.0, brush.0), [x.0, y.0, width.0, height.0].map(Real::from_int))
}
