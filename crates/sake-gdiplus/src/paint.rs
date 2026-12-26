//! GDI+ の長方形の塗りと線の 3 個の関数。どれも最後のエラーを変えない (guest/gdipfill.golden、guest/gdipdraw.golden)。

mod ink;
pub(super) mod print;

use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use sake_cpu::exec::MemFault;

use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, Extent, GpBrush, GpGraphics, GpPen};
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
use sake_gdiplus_rules::pixel::spot::{pixel, set_pixel};
use crate::objects::{self, Point};
use sake_gdiplus_rules::paint::area::{Reach, reach};
use sake_gdiplus_rules::paint::cover::{Cover, Strip};
use crate::paint::ink::Ink;
use sake_gdiplus_rules::paint::brush::{Samples, Stretch};
use sake_gdiplus_rules::paint::mix::{Deep, Mixer, deep};
use sake_gdiplus_rules::paint::sixteen::scatter_row;
use sake_gdiplus_rules::stroke::{reached, stroke, turned};
use crate::pen::Pen;
use sake_vector::real::Real;
use crate::status::{Answer, Status};

/// 塗りと線の関数。
pub static APIS: [Api; 3] = [
    api!(Gdiplus, "GdipDrawLineI", draw_line_i),
    api!(Gdiplus, "GdipFillRectangle", fill_rectangle),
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
    /// 塗ってよい画素の [列, 行] の範囲。
    clip: [Range<u32>; 2],
}

impl Canvas {
    /// 描いてよい画素の、重ならない [列, 行] の範囲の並び。切り抜きと `clip` の両方に入り、絵の中のもの。
    fn areas(&self) -> Vec<[Range<u32>; 2]> {
        let ((width, height), [columns, lines]) = (self.size, self.clip.map(|limit| limit.map(|(from, to)| from..to)));
        let span = |from: i32, to: i32| (i64::from(from), u64::from(to.max(from).abs_diff(from)));
        self.held
            .seen()
            .blocks()
            .iter()
            .map(|block| {
                let ((left, across), (top, down)) = (span(block.left, block.right), span(block.top, block.bottom));
                [Stretch { from: left, count: across }.within(columns.clone(), width), Stretch { from: top, count: down }.within(lines.clone(), height)]
            })
            .filter(|area| area.iter().all(|range| !range.is_empty()))
            .collect()
    }
}

impl Fill<'_> {
    /// 行 `y` の塗り `strip` の、画素ごとの色。
    ///
    /// # 契約
    /// - 拒む: [`Ink::row`] の拒むもの
    /// - 後: 筆の色を、一画素の `full` 個の標本のうち塗る数の割合で薄めた色 @test(sake::guests gdipfill::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Batch, &Strip, u32, u32) -> Result<Vec<u32>, MemFault>)]
    fn colors(&self, memory: &mut Batch<'_, '_>, strip: &Strip, y: u32, full: u32) -> Result<Vec<u32>, MemFault> {
        if strip.counts.is_empty() {
            return Ok(Vec::new());
        }
        let mut colors = self.ink.row(memory, y, strip.columns())?;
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
    /// - 変える: memory、mixer
    /// - 失敗: 変えうる memory、mixer — 書く途中で止まる
    ///
    /// 篩型で絞らない: 大きさはゲストの値でどの値でも
    #[flux_rs::spec(fn(&Self, &mut Batch, &mut Mixer) -> Result<(), MemFault>)]
    fn run(&self, memory: &mut Batch<'_, '_>, mixer: &mut Mixer<'_>) -> Result<(), MemFault> {
        let depth = deep(self.plane.format);
        let whole = matches!(depth, Deep::Indexed | Deep::Wide);
        let (full, lines) = self.cover.as_ref().map(|cover| (cover.full(), cover.lines(self.plane.height))).absent(Absent::Empty, (1, 0..0));
        for y in if whole { 0..self.plane.height } else { lines } {
            let [across, down] = &self.clip;
            let strip = match &self.cover {
                Some(cover) if down.contains(&y) => cover.strip(y, self.plane.width).trimmed(across),
                Some(_) | None => Strip::default(),
            };
            let columns = strip.columns();
            let touched = if whole { 0..self.plane.width } else { columns.clone() };
            if touched.is_empty() {
                continue;
            }
            let colors = self.colors(memory, &strip, y, full)?;
            let (at, _) = self.plane.place(touched.start, y);
            let count = touched.end.wrapping_sub(touched.start);
            let mut row = vec![0; self.plane.span(count)];
            memory.read(at, &mut row)?;
            if depth == Deep::Coarse {
                let [left, top] = self.scatter;
                scatter_row(self.plane.format, self.gamma, &mut row, &colors, (at.get(), (columns.start.wrapping_sub(left), y.wrapping_sub(top))));
            } else {
                lay_row(self.plane.format, mixer, &mut row, (count, &colors, columns.start.wrapping_sub(touched.start)));
            }
            memory.write(at, &row)?;
        }
        Ok(())
    }
}

/// 並び `format` の行 `row` の始めの `count` 個の画素を `mixer` で書き直す。`colors` は、`first` 番目の画素からの色。
///
/// # 契約
/// - 拒む: [`Mixer::over`] の拒むパレットか、行が短ければ `None`
/// - 後: 色のある画素には重ね、無い画素は [`Mixer::over`] に `None` を渡した値。行の端のバイトの残りは変えない @test(sake::guests gdiptile::the_default_host_matches_windows)
/// - 変える: mixer、row
/// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(PixelFormat, &mut Mixer, &mut [u8], (u32, &[u32], u32)) -> Option<()>)]
fn lay_row(format: PixelFormat, mixer: &mut Mixer<'_>, row: &mut [u8], (count, colors, first): (u32, &[u32], u32)) -> Option<()> {
    for index in 0..count {
        let value = pixel(format, row, index)?;
        let color = index.checked_sub(first).and_then(|at| colors.get(host_len(at))).copied();
        set_pixel(format, row, index, mixer.over(color, value)?)?;
    }
    Some(())
}

/// 描く先の絵。
#[derive(Debug)]
struct Canvas {
    /// 描く先。
    held: Settings,
    /// 画素の持ち主。
    onto: Onto,
    /// 絵の幅と高さ。
    size: (u32, u32),
    /// 描く画素の [列, 行] の範囲。
    clip: Clip,
}

/// 描く画素の持ち主。
#[derive(Clone, Copy, Debug)]
enum Onto {
    /// 絵のポインタ。
    Image(u32),
    /// GDI の DC の DIB。
    Dib(Plane),
}

/// 描く画素の [列, 行] の範囲。無い向きは絞らない。
pub(super) type Clip = [Option<(i64, i64)>; 2];

/// 描く先 `held` の絵。
fn canvas_of(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics) -> Result<Result<Canvas, Status>, End> {
    let canvas = |onto, plane: Plane| Canvas { held: held.settings(), onto, size: (plane.width, plane.height), clip: [None; 2] };
    Ok(match held.target {
        Target::Image(image) => sheet::held_sheet(ctx, api, image)?.map(|sheet| canvas(Onto::Image(image), sheet.plane)),
        Target::Dc(dc) => {
            let plane = needs::dc_plane(ctx, dc).ok_or_else(|| unsupported(api, GdiplusCase::PaintedDevice))?;
            Ok(canvas(Onto::Dib(plane), plane))
        }
        Target::Window(_) => return Err(unsupported(api, GdiplusCase::PaintedDevice)),
    })
}

/// 描く先 `onto` の画素と色表を開く。
///
/// # 契約
/// - 拒む: [`sheet::open_sheet`] の拒むもの
/// - 後: 絵なら [`sheet::open_sheet`] の答え、DC の DIB ならその画素と空の色表 @test(sake::guests gdipdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しと分け合う画素を分ける途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Onto) -> Result<Result<(Plane, Palette), Reply>, End>)]
fn open(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, onto: Onto) -> Result<Result<(Plane, Palette), Reply>, End> {
    match onto {
        Onto::Image(image) => sheet::open_sheet(ctx, api, image),
        Onto::Dib(plane) => Ok(Ok((plane, Palette::default()))),
    }
}

/// 描く先 `canvas` の `reach` の所を、筆 `brush` で塗る。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] と [`Ink::of`] の拒むもの、kome の失敗なら `End`
/// - 後: `reach` が大きすぎると言えば ValueOverflow、絵に触れなければ Ok で何もしない。触れて、絵を貸し出していれば GenericError、筆の色を決められなければ塗る画素の無い塗りをして GenericError、他は塗って Ok。画素に触れられなければ access violation の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows) @test(sake::guests gdipdraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Canvas, &Brush, Reach) -> Result<Reply, End>)]
fn paint(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas, brush: &Brush, reach: Reach) -> Result<Reply, End> {
    Ok(match cover_with(ctx, api, canvas, brush, reach)? {
        Ok(status) => status.reply(),
        Err(raised) => raised,
    })
}

/// 描く先 `canvas` の `reach` の所を、筆 `brush` で塗った状態。
///
/// # 契約
/// - 拒む: [`sheet::open_sheet`] と [`Ink::of`] の拒むもの、kome の失敗なら `End`
/// - 後: [`paint`] の状態。絵を貸し出しているか画素に触れられなければその答え @test(sake::guests gdipfill::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn cover_with(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas, brush: &Brush, reach: Reach) -> Result<Result<Status, Reply>, End> {
    let cover = match reach {
        Reach::TooLarge => return Ok(Ok(Status::ValueOverflow)),
        Reach::Outside => return Ok(Ok(Status::Ok)),
        Reach::Touches(cover) => cover,
    };
    let held = &canvas.held;
    let gamma = matches!(held.quality, 2 | 3);
    let ink = Ink::of(ctx, api, brush, (held.origin, gamma, held.page.dots()))?;
    let (plane, palette) = match open(ctx, api, canvas.onto)? {
        Ok(open) => open,
        Err(reply) => return Ok(Err(reply)),
    };
    let flat = matches!(ink, Ink::Even(_)) && !matches!(cover, Some(Cover::Shape(_)));
    let scatter = if flat { [0, 0] } else { held.origin };
    let (cover, done) = if matches!(ink, Ink::Void) { (None, Status::GenericError) } else { (cover, Status::Ok) };
    let areas = canvas.areas();
    let mut fill = Fill { plane, cover, ink: &ink, gamma, scatter, clip: [0..0, 0..0] };
    let mut mixer = Mixer::new(plane.format, gamma, &palette);
    let painted = abi::batch(ctx.process(), ctx.env(), |memory| {
        for [columns, lines] in &areas {
            fill.clip = [columns.start..columns.end, lines.start..lines.end];
            fill.run(memory, &mut mixer)?;
        }
        Ok(())
    })?;
    Ok(ctx.or_raise(painted).map(|()| done))
}

/// 筆 `brush` で、描く先 `graphics` の長方形 (x, y, 幅, 高さ) を塗る。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] と [`paint`] の拒むもの
/// - 後: 描く先か筆が NULL なら InvalidParameter。長方形は長さの単位と倍率で画素に直し、[`reach`] の所を塗る [`paint`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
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
        reach(rect.map(|value| value * dots), held.smoothing, canvas.size)
    } else {
        let [x, y, width, height] = rect;
        let corners = [(x, y), (x + width, y), (x + width, y + height), (x, y + height)].map(|(x, y)| {
            let moved = world.point(Point { x, y });
            Point { x: moved.x * dots, y: moved.y * dots }
        });
        turned(corners, (width, height), held.smoothing).ok_or_else(|| unsupported(api, GdiplusCase::TransformedDrawing))?
    };
    paint(ctx, api, &canvas, &brush, place)
}

/// `GdipDrawLineI(描く先, ペン, 始めの x, 始めの y, 終わりの x, 終わりの y)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] と [`paint`] の拒むもの
/// - 後: 描く先かペンが NULL なら InvalidParameter。[`stroke`] の所をペンの色で塗る [`paint`] の答え @test(sake::guests gdipdraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    let ends = [(x1, y1), (x2, y2)].map(|(x, y)| Point { x: Real::from_int(x.0) * scale + shift.x, y: Real::from_int(y.0) * scale + shift.y });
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpBrush, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn fill_rectangle(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, brush, x, y, width, height): (GpGraphics, GpBrush, Real, Real, Real, Real)) -> Result<Reply, End> {
    fill(ctx, "GdipFillRectangle", (graphics.0, brush.0), [x, y, width, height])
}

/// `GdipFillRectangleI(描く先, 筆, 左, 上, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`fill`] の拒むもの
/// - 後: 四つの値を単精度の数に直した [`fill`] の答え @test(sake::guests gdipfill::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, GpBrush, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn fill_rectangle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, brush, x, y, width, height): (GpGraphics, GpBrush, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    fill(ctx, "GdipFillRectangleI", (graphics.0, brush.0), [x.0, y.0, width.0, height.0].map(Real::from_int))
}
