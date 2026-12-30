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
use crate::pen::{PIXEL, Pen, Spec};
use sake_gdiplus_rules::paint::mix::{Blend, Mixer, Tones, low_word, recast};
use crate::status::{Answer, Status};
use sake_vector::real::Real;

mod pigment;

use pigment::{Pigment};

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
        let Some(pen) = Pen::of(Spec { color: solid, width: rule.width, unit: PIXEL }) else { return Ok(Status::InvalidParameter.reply()) };
        let reach = stroke(rule.ends, pen.nib(Real::ONE), (Real::ONE, smoothing), canvas.size);
        match cover_with(ctx, api, &canvas, &letters.brush, reach)? {
            Ok(Status::Ok) => {}
            Ok(status) => return Ok(status.reply()),
            Err(raised) => return Ok(raised),
        }
    }
    Ok(Status::Ok.reply())
}
