//! GDI+ の長方形の塗りと線の 3 個の関数。どれも最後のエラーを変えない (guest/gdipfill.golden、guest/gdipdraw.golden)。

mod ink;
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
use sake_gdiplus_rules::paint::area::{Reach, everywhere, reach};
use sake_gdiplus_rules::paint::cover::{Cover, Strip};
use crate::paint::ink::Ink;
use sake_gdiplus_rules::paint::brush::{Samples, Stretch};
use sake_gdiplus_rules::paint::mix::{Compose, Deep, Lay, Mixer, deep, lay_row, replace_row};
use sake_gdiplus_rules::paint::sixteen::{scatter_copy, scatter_row};
use sake_gdiplus_rules::stroke::{moved_ends, reached, stroke, turned};
use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::paint::row::{Scattered, Slot, Touched};
use crate::pen::Pen;
use sake_vector::real::Real;
use crate::status::{Answer, Status};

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

impl Canvas {
    /// 範囲 `area` を、借りた面の塗ってよい矩形で分けたもの。
    fn cut(&self, area: [Range<u32>; 2]) -> Vec<[Range<u32>; 2]> {
        let Some(rects) = &self.within else { return vec![area] };
        let part = |range: &Range<u32>, from: i32, to: i32| {
            // 範囲の中に寄せた値は 32 ビットに入る。
            let edge = |at: i32| match u32::try_from(i64::from(at).clamp(i64::from(range.start), i64::from(range.end))) {
                Ok(at) => at,
                Err(std::num::TryFromIntError { .. }) => range.end,
            };
            edge(from)..edge(to)
        };
        let [columns, lines] = &area;
        rects.iter().map(|rect| [part(columns, rect.left, rect.right), part(lines, rect.top, rect.bottom)]).collect()
    }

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
            .flat_map(|area| self.cut(area))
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
    fn run(&self, memory: &mut Batch<'_, '_>, store: &mut Store, mixer: &mut Mixer<'_>) -> Result<(), MemFault> {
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
            let span = Touched(touched.clone());
            let count = span.count();
            let mut row = vec![0; self.plane.span(count)];
            store.read(memory, at, &mut row)?;
            let lay = Lay { format: self.plane.format, count, colors: &colors, first: span.before(columns.start) };
            if depth == Deep::Coarse && self.compose == Compose::Copy {
                scatter_copy(self.plane.format, &mut row, (&colors, &strip), Scattered { origin: self.scatter, column: columns.start, line: y });
            } else if depth == Deep::Coarse {
                let phase = Scattered { origin: self.scatter, column: columns.start, line: y }.phase();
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
/// - 変える: memory、store、mixer
/// - 失敗: 変えうる memory、store、mixer — 書く途中で止まる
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
    /// 借りた面の塗ってよい矩形。絵なら無い。
    within: Option<Vec<clip::Block>>,
    /// 不透明な一色の、縁を滑らかにしない長方形の塗り。Windows は装置の面ではこれを GDI で塗り、画素の上位のバイトは 0 になる。
    gdi_fill: bool,
}

/// 描く画素の持ち主。
#[derive(Clone, Copy, Debug)]
enum Onto {
    /// 絵のポインタ。
    Image(u32),
    /// GDI の DC かウィンドウのクライアント域。
    Lent(Sheet),
}

/// 開いた画素の置き場所。
#[derive(Debug)]
pub(super) enum Store {
    /// ゲストのメモリ。
    Guest,
    /// 借りた面の行の写し。画素の番地は、写しの先頭からのバイトの位置。
    Lent {
        /// 借りた面。
        sheet: Sheet,
        /// 写した行。
        rows: Range<u32>,
        /// 写し。
        bytes: Vec<u8>,
        /// 塗った画素の上位のバイトを 0 にする。
        bare: bool,
    },
}

impl Store {
    /// 塗った画素の上位のバイトを 0 にするか。
    const fn bare(&self) -> bool {
        matches!(self, Store::Lent { bare: true, .. })
    }

    /// 番地 `at` からの画素を `into` に読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `MemFault`
    /// - 後: 置き場所のその番地のバイト @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows)
    /// - 変える: memory、into
    /// - 失敗: 変えうる memory、into — 読むために借りる。ゲストの状態は変えない
    pub(super) fn read(&self, memory: &mut Batch<'_, '_>, at: Va, into: &mut [u8]) -> Result<(), MemFault> {
        match self {
            Store::Guest => memory.read(at, into),
            Store::Lent { bytes, .. } => {
                let cells = Slot { at: at.get(), len: into.len() }.range().and_then(|range| bytes.get(range));
                into.copy_from_slice(cells.ok_or(MemFault { addr: at.get(), access: Access::Read, cause: Cause::NotPresent })?);
                Ok(())
            }
        }
    }

    /// 番地 `at` からの画素を `from` にする。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `MemFault`
    /// - 後: 置き場所のその番地のバイトが `from` @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows)
    /// - 変える: self、memory
    /// - 失敗: 変えうる self、memory — 書く途中で止まる
    pub(super) fn write(&mut self, memory: &mut Batch<'_, '_>, at: Va, from: &[u8]) -> Result<(), MemFault> {
        match self {
            Store::Guest => memory.write(at, from),
            Store::Lent { bytes, .. } => {
                let cells = Slot { at: at.get(), len: from.len() }.range().and_then(|range| bytes.get_mut(range));
                let cells = cells.ok_or(MemFault { addr: at.get(), access: Access::Write, cause: Cause::NotPresent })?;
                cells.copy_from_slice(from);
                Ok(())
            }
        }
    }
}

/// 描く画素の [列, 行] の範囲。無い向きは絞らない。
pub(super) type Clip = [Option<(i64, i64)>; 2];

/// 描く先 `held` の絵。
fn canvas_of(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics) -> Result<Result<Canvas, Status>, End> {
    let canvas = |onto, (width, height), within| Canvas { held: held.settings(), onto, size: (width, height), clip: [None; 2], within, gdi_fill: false };
    let sheet = match held.target {
        Target::Image(image) => return Ok(sheet::held_sheet(ctx, api, image)?.map(|sheet| canvas(Onto::Image(image), (sheet.plane.width, sheet.plane.height), None))),
        Target::Dc(dc) => Sheet::Dc(Hgdi(dc)),
        Target::Window(0) => return Err(unsupported(api, GdiplusCase::PaintedDevice)),
        Target::Window(window) => Sheet::Client(Hwnd(window)),
    };
    let lent = needs::lent(ctx, api, sheet)?;
    let size = lent.size();
    Ok(Ok(canvas(Onto::Lent(sheet), (size.width, size.height), Some(needs::covering(lent.clip()).met(&held.device).blocks().to_vec()))))
}

/// 描く先 `held` の、描いてよい面の画素の領域。
///
/// # 契約
/// - 拒む: [`canvas_of`] の拒むもの
/// - 後: 面の全体と、描く先を作ったときの DC の切り抜きの重なり。ウィンドウはクライアント域で、隠れた所も入る @test(sake::guests gdipvis::the_default_host_matches_windows) @test(sake::guests gdipclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 借りる途中で止まる
pub(super) fn surface_of(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics) -> Result<Result<clip::Area, Status>, End> {
    let canvas = match canvas_of(ctx, api, held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let (width, height) = canvas.size;
    let window = match canvas.onto {
        Onto::Lent(sheet) => sake_gdi32::draw::client_extent(&ctx.under().gdi, sheet),
        Onto::Image(_) => None,
    };
    Ok(Ok(clip::surface(window.absent(Absent::NotFound, Size { width, height })).met(&held.device)))
}

/// ポインタ `graphics` の描く先の絵。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`canvas_of`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は [`canvas_of`] の答え @test(sake::guests gdipmodeb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 借りる途中で止まる
fn cleared(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32) -> Result<Result<Canvas, Status>, End> {
    match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => canvas_of(ctx, api, &held),
        Err(status) => Ok(Err(status)),
    }
}

/// 描く先 `canvas` の画素と色表と置き場所を開く。
///
/// # 契約
/// - 拒む: [`sheet::open_sheet`] と [`needs::read_lent`] の拒むもの
/// - 後: 絵なら [`sheet::open_sheet`] の答え、DC かウィンドウならその描く行の写しと空の色表 @test(sake::guests gdipdc::the_default_host_matches_windows) @test(sake::guests gdipddb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しと分け合う画素を分ける途中で止まる
fn open(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, canvas: &Canvas) -> Result<Result<(Plane, Palette, Store), Reply>, End> {
    match canvas.onto {
        Onto::Image(image) => Ok(sheet::open_sheet(ctx, api, image)?.map(|(plane, palette)| (plane, palette, Store::Guest))),
        Onto::Lent(sheet) => {
            let areas = canvas.areas();
            let top = areas.iter().map(|[_, lines]| lines.start).min().absent(Absent::Empty, 0);
            let bottom = areas.iter().map(|[_, lines]| lines.end).max().absent(Absent::Empty, 0);
            let (width, height) = canvas.size;
            let rows = top..bottom;
            let (values, on_device) = needs::read_lent(ctx, api, sheet, rows.clone())?;
            let bytes = values.into_iter().flat_map(u32::to_le_bytes).collect();
            let copy = Copy32 { width, top };
            let plane = Plane { format: PixelFormat::Rgb32, width, height, stride: copy.stride(), scan0: copy.origin() };
            Ok(Ok((plane, Palette::default(), Store::Lent { sheet, rows, bytes, bare: canvas.gdi_fill && on_device })))
        }
    }
}

/// 開いた置き場所 `store` を閉じる。
///
/// # 契約
/// - 拒む: [`needs::write_lent`] の拒むもの
/// - 後: 借りた面なら写しを書き戻す @test(sake::guests gdipddb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn close(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, store: Store) -> Result<(), End> {
    match store {
        Store::Guest => Ok(()),
        Store::Lent { sheet, rows, bytes, .. } => {
            let (cells, _) = bytes.as_chunks::<4>();
            let values: Vec<u32> = cells.iter().map(|cell| u32::from_le_bytes(*cell)).collect();
            needs::write_lent(ctx, api, sheet, rows, &values)
        }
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
    let compose = Compose::of(held.mode);
    let ink = Ink::of(ctx, api, brush, (held.origin, gamma, held.page.dots()))?;
    let (plane, palette, mut store) = match open(ctx, api, canvas)? {
        Ok(open) => open,
        Err(reply) => return Ok(Err(reply)),
    };
    if compose == Compose::Copy && (gamma || deep(plane.format) == Deep::Wide) {
        return Err(unsupported(api, GdiplusCase::UnmeasuredCopy));
    }
    let flat = matches!(ink, Ink::Even(_)) && !matches!(cover, Some(Cover::Shape(_)));
    let scatter = if flat { [0, 0] } else { held.origin };
    let (cover, done) = if matches!(ink, Ink::Void) { (None, Status::GenericError) } else { (cover, Status::Ok) };
    let areas = canvas.areas();
    let mut fill = Fill { plane, cover, ink: &ink, gamma, scatter, compose, clip: [0..0, 0..0] };
    let mut mixer = Mixer::new(plane.format, gamma, &palette).composing(compose);
    let painted = abi::batch(ctx.process(), ctx.env(), |memory| {
        for [columns, lines] in &areas {
            fill.clip = [columns.start..columns.end, lines.start..lines.end];
            fill.run(memory, &mut store, &mut mixer)?;
        }
        Ok(())
    })?;
    if let Err(raised) = ctx.or_raise(painted) {
        return Ok(Err(raised));
    }
    close(ctx, api, store)?;
    Ok(Ok(done))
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Number)) -> Result<Reply, End>)]
fn graphics_clear(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, color): (GpGraphics, Number)) -> Result<Reply, End> {
    const API: &str = "GdipGraphicsClear";
    let canvas = match cleared(ctx, API, graphics.0)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(status.reply()),
    };
    let mut settings = canvas.held;
    settings.mode = 1;
    let (width, height) = canvas.size;
    let place = everywhere(Size { width, height });
    paint(ctx, API, &Canvas { held: settings, ..canvas }, &Brush::Solid { color: color.0 }, place)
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
