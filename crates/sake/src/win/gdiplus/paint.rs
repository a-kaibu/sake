//! GDI+ の長方形の塗りの 2 個の関数。どちらも最後のエラーを変えない (guest/gdipfill.golden)。

mod area;
mod ink;
mod mix;
mod ramp;
mod sixteen;

use std::ops::Range;

use sake_cpu::exec::MemFault;

use crate::end::End;
use crate::guest::host_len;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Batch};
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::graphics::{Graphics, Target};
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::sheet::{self, Plane};
use crate::win::gdiplus::image::turn::{pixel, set_pixel};
use crate::win::gdiplus::objects;
use crate::win::gdiplus::paint::area::{Area, Reach, reach};
use crate::win::gdiplus::paint::ink::{Ink, shared_color};
use crate::win::gdiplus::paint::mix::{Deep, Mixer, deep};
use crate::win::gdiplus::paint::sixteen::scatter_row;
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 塗りの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipFillRectangle", fill_rectangle),
    api!(Gdiplus, "GdipFillRectangleI", fill_rectangle_i),
];

/// 絵への一つの塗り。
#[derive(Debug)]
struct Fill<'a> {
    /// 描く先の画素。
    plane: Plane,
    /// 塗る画素。
    area: Option<Area>,
    /// 筆の色。
    ink: &'a Ink,
    /// 光の強さに比例する値で混ぜるか。
    gamma: bool,
    /// 粗い色を散らす表の原点。
    scatter: [u32; 2],
}

impl Fill<'_> {
    /// 行 `y` の、画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: [`Ink::row`] の拒むもの
    /// - 後: 筆の色を、塗る標本の数の割合で薄めた色。塗る標本の無い行では空 @test(sake::guests gdipfill::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Batch, Area, u32, Range<u32>) -> Result<Vec<u32>, MemFault>)]
    fn colors(&self, memory: &mut Batch<'_, '_>, area: Area, y: u32, columns: Range<u32>) -> Result<Vec<u32>, MemFault> {
        let (down, full) = (area.down.count(y), area.full());
        if down == 0 || columns.is_empty() {
            return Ok(Vec::new());
        }
        let mut colors = self.ink.row(memory, y, columns.clone())?;
        for (color, x) in colors.iter_mut().zip(columns) {
            *color = shared_color(*color, area.across.count(x).wrapping_mul(down), full);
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
        let columns = self.area.map_or(0..0, |area| area.across.pixels(self.plane.width));
        let lines = self.area.map_or(0..0, |area| area.down.pixels(self.plane.height));
        let touched = if whole { 0..self.plane.width } else { columns.clone() };
        for y in if whole { 0..self.plane.height } else { lines } {
            let colors = match self.area {
                Some(area) => self.colors(memory, area, y, columns.clone())?,
                None => Vec::new(),
            };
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

/// 筆 `brush` で、描く先 `graphics` の長方形 (x, y, 幅, 高さ) を塗る。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`sheet::sole_sheet`] と [`Ink::of`] の拒むもの、描く先が絵でなければ `PaintedDevice`、kome の失敗なら `End`
/// - 後: 描く先か筆が NULL なら InvalidParameter。長方形は長さの単位と倍率で画素に直す。[`reach`] が大きすぎると言えば ValueOverflow、絵に触れなければ Ok で何もしない。触れて、絵を貸し出していれば GenericError、筆の色を決められなければ塗る画素の無い塗りをして GenericError、他は塗って Ok。画素に触れられなければ access violation の答え @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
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
    let Target::Image(image) = held.target else { return Err(unsupported(api, GdiplusCase::PaintedDevice)) };
    let plane = match sheet::held_sheet(ctx, api, image)? {
        Ok(sheet) => sheet.plane,
        Err(status) => return Ok(status.reply()),
    };
    let dots = held.page.dots();
    let area = match reach(rect.map(|value| value * dots), held.smoothing, (plane.width, plane.height)) {
        Reach::TooLarge => return Ok(Status::ValueOverflow.reply()),
        Reach::Outside => return Ok(Status::Ok.reply()),
        Reach::Touches(area) => area,
    };
    let gamma = matches!(held.quality, 2 | 3);
    let ink = Ink::of(ctx, api, &brush, (held.origin, gamma, dots))?;
    let key = match sheet::sole_sheet(ctx, api, image)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let sheet = sheet::sheet_at(ctx, key)?;
    if sheet.loan.is_some() {
        return Ok(Status::GenericError.reply());
    }
    let (plane, palette) = (sheet.plane, sheet.palette.clone());
    let scatter = if matches!(ink, Ink::Even(_)) { [0, 0] } else { held.origin };
    let (area, done) = if matches!(ink, Ink::Void) { (None, Status::GenericError) } else { (area, Status::Ok) };
    let fill = Fill { plane, area, ink: &ink, gamma, scatter };
    let mut mixer = Mixer::new(plane.format, gamma, &palette);
    let painted = abi::batch(ctx.process(), ctx.env(), |memory| fill.run(memory, &mut mixer))?;
    Ok(ctx.or_raise(painted).err().unwrap_or(done.reply()))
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn fill_rectangle(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, brush, x, y, width, height): (u32, u32, Real, Real, Real, Real)) -> Result<Reply, End> {
    fill(ctx, "GdipFillRectangle", (graphics, brush), [x, y, width, height])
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, i32, i32, i32, i32)) -> Result<Reply, End>)]
fn fill_rectangle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, brush, x, y, width, height): (u32, u32, i32, i32, i32, i32)) -> Result<Reply, End> {
    fill(ctx, "GdipFillRectangleI", (graphics, brush), [x, y, width, height].map(Real::from_int))
}
