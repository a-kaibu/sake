//! GDI+ の塗り・線・絵・文字を描く先の画素へ置く処理。どの関数も最後のエラーを変えない (guest/gdipfill.golden、guest/gdipdraw.golden)。

pub mod calls;
pub mod curves;
pub mod filled;
pub mod nearest;
mod dashes;
pub mod outlines;
mod stroking;
pub mod pies;
pub mod ellipse;
mod canvas;
mod cover;
mod ink;
pub mod picture;
pub mod polygon;
pub mod print;
pub mod regions;
pub mod splines;
pub mod visible;
mod shaped;
#[cfg(test)]
pub(crate) mod tests;

use core::ops::Range;

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::lending::{self, Sheet};
use sake_gdiplus_rules::attributes::Attributes;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::paint::brush::Samples;
use sake_gdiplus_rules::paint::cover::{Cover, Line, Strip};
use sake_gdiplus_rules::paint::mix::{Compose, Deep, Lay, Mixer, deep, lay_row, replace_row};
use sake_gdiplus_rules::paint::row::{Scattered, Touched};
use sake_gdiplus_rules::paint::sixteen::{scatter_copy, scatter_row};
use sake_gdiplus_rules::pen::Pen;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::region::Region;
use sake_gdiplus_rules::status::Status;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::image::calls as images;
#[cfg(test)]
use crate::image::sheets::Sheets;
use crate::paint::ink::Ink;
use sake_gdiplus_rules::path::Path;

use canvas::{Canvas, Store, canvas_of, close, open, surface_of};
use cover::{cover_ink, cover_with};

/// 描く関数の借りる状態。
pub struct State<'a> {
    /// 絵と描く先とゲストのメモリ。
    pub image: images::State<'a>,
    /// 筆の表。
    pub brushes: &'a BTreeMap<u32, Brush>,
    /// ペンの表。
    pub pens: &'a BTreeMap<u32, Pen>,
    /// `ImageAttributes` の表。
    pub attributes: &'a BTreeMap<u32, Attributes>,
    /// 道の表。
    pub paths: &'a BTreeMap<u32, Path>,
    /// 領域の表。
    pub regions: &'a mut BTreeMap<u32, Region>,
    /// GDI の DC とウィンドウ。
    pub gdi: &'a mut dyn sake_gdi32_core::letter::Screen,
}

impl State<'_> {
    /// 短い間の借り直し。
    #[must_use]
    pub fn reborrow(&mut self) -> State<'_> {
        State {
            image: self.image.reborrow(),
            brushes: self.brushes,
            pens: self.pens,
            regions: &mut *self.regions,
            attributes: self.attributes,
            paths: self.paths,
            gdi: &mut *self.gdi,
        }
    }
}

/// 描いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// 終わった。
    Done(Status),
    /// 描く先の絵が画素を写しと分け合っているので、先に分ける。値は絵のポインタ。
    Split(u32),
}

/// ゲストのメモリの画素の番地。
pub trait Placed {
    /// 画素 `at` を含むバイトの番地と、そのバイトの中で前にある画素の数。
    fn place(&self, at: Point<u32>) -> (Va, u32);
}

impl Placed for Plane {
    fn place(&self, at: Point<u32>) -> (Va, u32) {
        let (at, before) = self.byte_of(at);
        (Va::new(at), before)
    }
}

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
    #[flux_rs::spec(fn(&Self, &mut Guest, &Strip, u32, u32) -> Result<Vec<u32>, Halt>)]
    fn colors(&self, memory: &mut Guest<'_>, strip: &Strip, y: u32, full: u32) -> Result<Vec<u32>, Halt> {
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
    fn run(&self, memory: &mut Guest<'_>, store: &mut Store, mixer: &mut Mixer<'_>) -> Result<(), Halt> {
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
            let (at, _) = self.plane.place(Point { x: touched.start, y });
            let span = Touched(touched.clone());
            let count = span.count();
            let mut row = vec![0; self.plane.span(count)];
            store.read(memory, at, &mut row)?;
            let lay = Lay { format: self.plane.format, count, colors: &colors, first: span.before(columns.start), counts: &strip.counts };
            if depth == Deep::Coarse && self.compose == Compose::Copy {
                scatter_copy(self.plane.format, &mut row, (&colors, &strip), Scattered { origin: self.scatter, column: columns.start, line: y });
            } else if depth == Deep::Coarse {
                let phase = Scattered { origin: self.scatter, column: columns.start, line: y };
                scatter_row(self.plane.format, self.gamma, &mut row, &colors, (at.get(), phase));
            } else if self.compose == Compose::Copy {
                replace_row(mixer, &mut row, lay);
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
fn remix(memory: &mut Guest<'_>, (plane, store): (&Plane, &mut Store), mixer: &mut Mixer<'_>) -> Result<(), Halt> {
    if plane.width == 0 {
        return Ok(());
    }
    for y in 0..plane.height {
        let (at, _) = plane.place(Point { x: 0, y });
        let count = Touched(0..plane.width).count();
        let mut row = vec![0; plane.span(count)];
        store.read(memory, at, &mut row)?;
        lay_row(mixer, &mut row, Lay { format: plane.format, count, colors: &[], first: 0, counts: &[] });
        store.write(memory, at, &row)?;
    }
    Ok(())
}

/// 描く画素の [列, 行] の範囲。無い向きは絞らない。
pub(super) type Clip = [Option<(i64, i64)>; 2];
