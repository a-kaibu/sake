//! 文字の画素を絵に重ねる規則。
//!
//! 16 の標本の濃さは、描く先のコントラストで決まる不透明度 (`INKS`) として筆の色に掛け、塗りと同じ規則で重ねる。三色の濃さは、描く先の色と
//! 筆の色を光の強さ (`LINEAR`) に直して混ぜ、色の値 (`CURVED`) に戻す。guest/gdipstr.golden の全ての画素と一致する。

#[cfg(kani)]
mod proofs;

use sake_gdiplus_rules::text::copied::{Cell, Seen};
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::paint::row::Touched;
use crate::image::sheet::Placed as _;
use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use sake_cpu::exec::MemFault;

use sake::end::End;
use sake::guest::{host_len, len64};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Batch};
use sake_gdi32::text::letter::{Depth, Row};
use crate::Gdiplus;
use crate::brush::Brush;
use crate::paint::ink::Ink;
use crate::graphics::Graphics;
use sake_gdiplus_rules::pixel::convert::{Alpha, premultiplied};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use crate::image::sheet::Plane;
use sake_gdiplus_rules::pixel::spot::{pixel, set_pixel};
use crate::objects::Point;
use sake_gdiplus_rules::paint::area::ROUGH;
use sake_gdiplus_rules::stroke::stroke;
use sake_gdiplus_rules::paint::brush::Stretch;
use crate::paint::{Canvas, Clip, Store, canvas_of, close, cover_with, open, remix};
use sake_gdiplus_rules::paint::cover::Strip;
use sake_gdiplus_rules::paint::mix::{Deep, deep};
use sake_gdiplus_rules::paint::row::Scattered;
use sake_gdiplus_rules::paint::sixteen::{scatter_copy, scatter_row};
use crate::pen::{PIXEL, Pen};
use sake_gdiplus_rules::paint::mix::{Blend, Mixer, Tones, low_word, recast};
use crate::status::{Answer, Status};
use sake_vector::real::Real;

include!(concat!(env!("OUT_DIR"), "/shading_table.rs"));

/// 線の縁を滑らかにする番号 (SmoothingModeAntiAlias8x4)。
const SMOOTH: u32 = 4;
/// 三色の濃さの最大。
const FULL: u8 = 6;

/// 描く文字。
#[derive(Debug)]
pub(crate) struct Print {
    /// 描く形。
    pub(crate) figure: Figure,
    /// 塗る筆。
    pub(crate) brush: Brush,
    /// 描く画素の [列, 行] の範囲。
    pub(crate) clip: Clip,
}

/// 文字の形と、その下線と打ち消し線。
#[derive(Debug)]
pub(crate) struct Figure {
    /// 文字の画素の濃さ。
    pub(crate) rows: Vec<Row>,
    /// 文字の後に引く線。
    pub(crate) rules: Vec<Rule>,
    /// 線の縁を滑らかにするか。
    pub(crate) smooth: bool,
    /// SourceCopy の灰色の字の、`rows` と同じ並びの、その行の字の箱 [列, 行]。箱の全てが描ける所にある字は、覆いが 0 の画素も書く。他の描き方では空。
    pub(crate) cells: Vec<Option<Cell>>,
}

/// 下線か打ち消し線。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    /// 両端 (画素)。
    pub(crate) ends: [Point; 2],
    /// 太さ (画素)。
    pub(crate) width: Real,
}

/// 筆の色と、コントラストで決まる表。
#[derive(Clone, Copy, Debug)]
struct Pigment {
    /// 筆の色の青・緑・赤。
    color: [u8; 3],
    /// 筆の不透明度。
    alpha: u8,
    /// 塗る標本の数ごとの不透明度。
    inks: &'static [u8; 17],
    /// 色の値の光の強さ。
    linear: &'static [u8; 256],
    /// 光の強さの色の値。
    curved: &'static [u8; 256],
}

/// 並び `format` の画素 `value` を読んで、何も重ねずに書き戻した値。
///
/// # 契約
/// - 後: Argb32 は、不透明度を掛けて戻した値。他は変わらない @test(sake::guests gdipink::the_default_host_matches_windows)
fn returned(format: PixelFormat, value: u64) -> u64 {
    if format == PixelFormat::Argb32 { recast(PixelFormat::Pargb32, format, recast(format, PixelFormat::Pargb32, value)) } else { value }
}

impl Pigment {
    /// 色 `color` の、コントラスト `contrast` の描き方。
    fn of(color: u32, contrast: u32) -> Option<Pigment> {
        let at = host_len(contrast);
        let [blue, green, red, alpha] = color.to_le_bytes();
        Some(Pigment { color: [blue, green, red], alpha, inks: INKS.get(at)?, linear: LINEAR.get(at)?, curved: CURVED.get(at)? })
    }

    /// 不透明度を掛けた色 `color` の筆の描き方。表は同じ。
    fn recolored(&self, color: u32) -> Pigment {
        let [blue, green, red, alpha] = low_word(recast(PixelFormat::Pargb32, PixelFormat::Argb32, u64::from(color))).to_le_bytes();
        Pigment { color: [blue, green, red], alpha, ..*self }
    }

    /// 画素の色 `shade` (不透明度を掛けた値) の筆は色に、無ければ一色の筆を、不透明度 `ink` で薄めた色。
    fn inked(&self, shade: Option<u32>, ink: u8) -> u32 {
        match shade {
            Some(shade) => u32::from_le_bytes(shade.to_le_bytes().map(|value| premultiplied(value, Alpha(ink)))),
            None => self.thinned(ink),
        }
    }

    /// 不透明度 `ink` で薄めた、不透明度を掛けた筆の色。
    ///
    /// # 契約
    /// - 後: 不透明度の積を丸めてから色に掛けた値 @kani(gdiplus_printed_inks)
    fn thinned(&self, ink: u8) -> u32 {
        let alpha = premultiplied(self.alpha, Alpha(ink));
        let [blue, green, red] = self.color.map(|value| premultiplied(value, Alpha(alpha)));
        u32::from_le_bytes([blue, green, red, alpha])
    }

    /// 並び `format` の画素 `value` に、三色の濃さ `levels` (赤・緑・青) で重ねた値。
    ///
    /// # 契約
    /// - 後: 三色とも 0 か、透明な筆なら [`returned`]。他は、不透明度を掛けた色に [`Pigment::blended`] で混ぜた不透明な色で、全て塗る不透明な筆は筆の色 @test(sake::guests gdipstr::the_default_host_matches_windows)
    fn tinted(&self, format: PixelFormat, value: u64, [red, green, blue]: [u8; 3]) -> u64 {
        let levels = [blue, green, red];
        if levels == [0; 3] || self.alpha == 0 {
            return returned(format, value);
        }
        let under = if format == PixelFormat::Rgb32 { value } else { recast(format, PixelFormat::Pargb32, value) };
        let mut mixed = [0; 3];
        if levels == [FULL; 3] && self.alpha == u8::MAX {
            mixed = self.color;
        } else {
            for (((to, ink), under), level) in mixed.iter_mut().zip(self.color).zip(low_word(under).to_le_bytes()).zip(levels) {
                *to = Tones { linear: self.linear, curved: self.curved, alpha: self.alpha }.blended(Blend { ink, under, level });
            }
        }
        let [blue, green, red] = mixed;
        u64::from(u32::from_le_bytes([blue, green, red, u8::MAX]))
    }

    /// 16 ビットの色の並び `format` の行 `row` に、濃さ `depths` の筆の色を散らして書く。行の始めの画素の番地は `address`、位置は `corner`。
    ///
    /// # 契約
    /// - 拒む: 行が短ければ `None`
    /// - 後: SourceCopy なら塗る画素だけを置き換える [`scatter_copy`]、他は重ねる [`scatter_row`] の値 @test(sake::guests gdiptf::the_default_host_matches_windows)
    /// - 失敗: 変えうる row — 短い行の終わりまで書く
    fn scatter(&self, format: PixelFormat, copy: bool, row: &mut [u8], (depths, blanks, shades): (&[Depth], bool, &[u32]), (address, (column, line)): (u32, (u32, u32))) -> Option<()> {
        let mut colors = Vec::with_capacity(depths.len());
        let mut counts = Vec::with_capacity(depths.len());
        for (index, depth) in depths.iter().enumerate() {
            let shade = shades.get(index).copied();
            let (color, count) = match depth {
                Depth::Whole => (self.inked(shade, u8::MAX), 1),
                Depth::Of16(0) => (0, u32::from(blanks)),
                Depth::Of16(count) => (self.inked(shade, self.inks.get(usize::from(*count)).copied()?), 1),
                Depth::Each(_) => return None,
            };
            colors.push(color);
            counts.push(count);
        }
        // 一色でない筆は、塗らない画素を元のまま残す (guest/gdippt.golden)
        let held = if shades.is_empty() { Vec::new() } else { row.to_vec() };
        let scattered = if copy {
            scatter_copy(format, row, (&colors, &Strip { first: 0, counts }), Scattered { origin: [0, 0], column, line })
        } else {
            scatter_row(format, false, row, &colors, (address, Scattered { origin: [0, 0], column, line }))
        };
        for ((pixel, was), depth) in row.as_chunks_mut::<2>().0.iter_mut().zip(held.as_chunks::<2>().0).zip(depths) {
            if matches!(depth, Depth::Of16(0)) {
                *pixel = *was;
            }
        }
        scattered
    }

    /// 画素の並び `row` の始めの画素から、濃さ `depths` を順に重ねる。
    ///
    /// # 契約
    /// - 拒む: 行が短ければ `None`
    /// - 後: 塗らない画素は [`returned`] @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 失敗: 変えうる mixer、row — 拒まれた画素の前まで書く
    #[flux_rs::spec(fn(&Self, PixelFormat, &mut Mixer, &mut [u8], (&[Depth], bool, &[u32])) -> Option<()>)]
    fn lay(&self, format: PixelFormat, mixer: &mut Mixer<'_>, row: &mut [u8], (depths, blanks, shades): (&[Depth], bool, &[u32])) -> Option<()> {
        // 48 ビットの色の絵は描く前に全体を直してあり、塗らない画素はもう直さない
        // 一色でない筆は、塗らない画素を直さない (guest/gdippt.golden)
        let settled = format == PixelFormat::Rgb48 || !shades.is_empty();
        let kept = |mixer: &Mixer<'_>, value| if settled || mixer.copies() { value } else { returned(format, value) };
        for (index, depth) in (0_u32..).zip(depths) {
            let value = pixel(format, row, index)?;
            let shade = shades.get(host_len(index)).copied();
            let laid = match depth {
                Depth::Whole => mixer.over(Some(self.inked(shade, u8::MAX)), value)?,
                Depth::Of16(0) if blanks => mixer.over(Some(0), value)?,
                Depth::Of16(0) => kept(mixer, value),
                Depth::Of16(count) => mixer.over(Some(self.inked(shade, self.inks.get(usize::from(*count)).copied()?)), value)?,
                Depth::Each(levels) => {
                    let pigment = match shade {
                        Some(shade) => self.recolored(shade),
                        None => *self,
                    };
                    pigment.tinted(format, value, *levels)
                }
            };
            set_pixel(format, row, index, laid)?;
        }
        Some(())
    }
}

impl Print {
    /// 絵 `plane` に描く。
    ///
    /// # 契約
    /// - 拒む: 絵の画素に触れられなければ `MemFault`
    /// - 後: 範囲と絵の中の画素に、行の順に重ねる @test(sake::guests gdipstr::the_default_host_matches_windows)
    fn run(&self, memory: &mut Batch<'_, '_>, (plane, store): (&Plane, &mut Store), (pigment, ink): (&Pigment, &Ink), mixer: &mut Mixer<'_>, [columns, lines]: &[Range<u32>; 2]) -> Result<(), MemFault> {
        let span = |range: &Range<u32>| Some((i64::from(range.start), i64::from(range.end)));
        let (columns, lines) = (span(columns), span(lines));
        // 一字でも描ける所からはみ出す並びは、どの字も覆いが 0 の画素を書かない (guest/gdipmodeu.golden)
        let cut = Seen { limits: [columns, lines], size: [plane.width, plane.height] }.cut(&self.figure.cells);
        for (index, row) in self.figure.rows.iter().enumerate() {
            let blanks = self.figure.cells.get(index).and_then(Option::as_ref).is_some_and(|held| !cut.contains(&held.run));
            let touched = Stretch { from: row.left, count: len64(row.depths.len()) }.within(columns.map(|(from, to)| from..to), plane.width);
            let Some(y) = Stretch { from: row.row, count: 1 }.within(lines.map(|(from, to)| from..to), plane.height).next() else { continue };
            let span = Touched(touched.clone());
            let depths = span.past(row.left).and_then(|skipped| row.depths.get(skipped..)).absent_default(Absent::PastEnd);
            let depths = depths.get(..touched.len()).absent(Absent::PastEnd, depths);
            if touched.is_empty() {
                continue;
            }
            let (at, _) = plane.place(touched.start, y);
            let mut bytes = vec![0; plane.span(span.count())];
            store.read(memory, at, &mut bytes)?;
            // 一色の筆は、不透明度を掛ける前の色をそのまま使う
            let shades = match ink {
                Ink::Even(_) => Vec::new(),
                Ink::Mesh { .. } | Ink::Tiles(_) | Ink::Turned(_) | Ink::Ramp(_) | Ink::Image(_) | Ink::Void => ink.row(memory, y, touched.clone())?,
            };
            if deep(plane.format) == Deep::Coarse {
                // 16 ビットの色の絵は、塗りと同じに散らして書く。表の原点は絵の左上 (guest/gdiptf.golden)
                pigment.scatter(plane.format, mixer.copies(), &mut bytes, (depths, blanks, &shades), (at.get(), (touched.start, y)));
            } else {
                pigment.lay(plane.format, mixer, &mut bytes, (depths, blanks, &shades));
            }
            store.write(memory, at, &bytes)?;
        }
        Ok(())
    }
}

/// 描く先 `held` に文字 `letters` を描く。
///
/// # 契約
/// - 拒む: [`canvas_of`] と [`sheet::sole_sheet`] と [`Ink::of`] の拒むもの、色を決められない筆か、16 ビットの色の絵への SourceCopy の一色でない筆なら `PatternedText`、番号の絵か 64 ビットの絵への文字と、32 ビットでない色の並びの絵への色ごとの濃さの文字か光の強さで混ぜる文字なら `PrintedFormat`、kome の失敗なら `End`
/// - 後: 絵が無ければその状態。絵を貸し出していれば GenericError、他は描いて Ok。画素に触れられなければ access violation の答え @test(sake::guests gdipstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Graphics, &Print) -> Result<Reply, End>)]
pub(crate) fn print(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, held: &Graphics, letters: &Print) -> Result<Reply, End> {
    let canvas = match canvas_of(ctx, api, held)? {
        Ok(canvas) => Canvas { clip: letters.clip, ..canvas },
        Err(status) => return Ok(status.reply()),
    };
    let (plane, palette, mut store) = match open(ctx, api, &canvas)? {
        Ok(open) => open,
        Err(reply) => return Ok(reply),
    };
    let solid = match letters.brush {
        Brush::Solid { color } => color,
        Brush::Hatch { .. } | Brush::Texture(_) | Brush::Line(_) | Brush::PathGradient(_) => 0xff00_0000,
    };
    let Some(pigment) = Pigment::of(solid, canvas.held.contrast) else { return Ok(Status::InvalidParameter.reply()) };
    let gamma = matches!(canvas.held.quality, 2 | 3);
    let compose = Compose::of(canvas.held.mode);
    if gamma && compose == Compose::Copy {
        return Err(unsupported(api, GdiplusCase::UnmeasuredCopy));
    }
    // 番号の絵と 64 ビットの絵への文字は Windows と合わせられていない。他の 32 ビットでない絵への、色ごとの濃さの文字と光の強さで混ぜる文字は測っていない
    let thirty_two = matches!(plane.format, PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32);
    let ported = thirty_two || matches!(deep(plane.format), Deep::Coarse) || matches!(plane.format, PixelFormat::Rgb24 | PixelFormat::Rgb48);
    if !ported || !thirty_two && (gamma || letters.figure.rows.iter().any(|row| row.depths.iter().any(|depth| matches!(depth, Depth::Each(_))))) {
        return Err(unsupported(api, GdiplusCase::PrintedFormat));
    }
    let ink = Ink::of(ctx, api, &letters.brush, (canvas.held.origin, gamma, canvas.held.page.dots()))?;
    // 色を決められない筆の文章は測っていない。16 ビットの色の絵への SourceCopy の一色でない筆の散らし方は Windows と合っていない
    let patterned_copy = compose == Compose::Copy && deep(plane.format) == Deep::Coarse && !matches!(ink, Ink::Even(_));
    if matches!(ink, Ink::Void) || patterned_copy {
        return Err(unsupported(api, GdiplusCase::PatternedText));
    }
    let mut mixer = Mixer::new(plane.format, gamma, &palette).composing(compose);
    let areas = canvas.areas();
    let painted = abi::batch(ctx.process(), ctx.env(), |memory| {
        // 48 ビットの色の絵は、塗りと同じに、絵の全体を混ぜる色へ直して書き戻す (guest/gdiptf.golden)
        if plane.format == PixelFormat::Rgb48 && !areas.is_empty() {
            remix(memory, (&plane, &mut store), &mut mixer)?;
        }
        for area in &areas {
            letters.run(memory, (&plane, &mut store), (&pigment, &ink), &mut mixer, area)?;
        }
        Ok(())
    })?;
    if let Err(raised) = ctx.or_raise(painted) {
        return Ok(raised);
    }
    close(ctx, api, store)?;
    let smoothing = if letters.figure.smooth { SMOOTH } else { ROUGH };
    for rule in &letters.figure.rules {
        let Some(pen) = Pen::of(solid, rule.width, PIXEL) else { return Ok(Status::InvalidParameter.reply()) };
        let reach = stroke(rule.ends, pen.nib(Real::ONE), (Real::ONE, smoothing), canvas.size);
        match cover_with(ctx, api, &canvas, &letters.brush, reach)? {
            Ok(Status::Ok) => {}
            Ok(status) => return Ok(status.reply()),
            Err(raised) => return Ok(raised),
        }
    }
    Ok(Status::Ok.reply())
}
