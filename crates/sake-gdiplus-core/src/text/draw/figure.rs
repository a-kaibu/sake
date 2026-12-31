//! 描く画素の図形を作る。

use crate::cases::GdiplusCase;
use crate::paint::print::Figure;
use crate::text::Hint;
use crate::text::Setting;
use crate::text::Text;
use sake_gdi32_core::letter::ACROSS;
use sake_gdi32_core::letter::FINE;
use sake_gdi32_core::letter::Row as Strip;
use sake_gdi32_core::letter::Sized;
use sake_gdi32_core::letter::plate;
use sake_gdiplus_rules::decoration::snapped;
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::ranges::Row;
use sake_gdiplus_rules::text::copied::Cell as Boxed;
use sake_gdiplus_rules::text::copied::Edges;
use sake_gdiplus_rules::text::fit::Strung;
use sake_gdiplus_rules::text::fit::pixel;
use sake_gdiplus_rules::text::measure::Size;
use sake_gdiplus_rules::text::measure::whole;
use sake_gdiplus_rules::text::pace::Parts;
use sake_gdiplus_rules::text::pace::Scaled;
use sake_gdiplus_rules::text::pace::Steps;
use sake_geom::Point as Offset;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use super::LARGEST;
use super::LARGEST_COLOR;
use super::LARGEST_GRAY;
use super::Line;
use super::Lines;
use super::MONOSPACED;
use super::Molds;
use super::Run;
use super::SIXTHS;
use super::SMALLEST;
use super::Style;
use super::copied;

impl Text<'_> {
    /// 描く字の画素。`dots` は描く先の長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 拒む: 測っていない大きさなら `UnmeasuredLetterSize`、読めないか測っていない形の字なら `UndrawableLetter`、
    ///   [`Text::single`] と [`Text::stacked`] と [`Text::placed`] と [`Text::spread`] の拒むもの
    /// - 後: 上の規則の画素 @test(sake::guests gdipstr::the_default_host_matches_windows)
    pub(in crate::text) fn drawn(&self, size: Size, setting: Setting, dots: Real, compose: Compose) -> Result<Figure, GdiplusCase> {
        let (lines, mut molds, em, down) = self.molded(size, setting, dots)?;
        let (style, sized) = (molds.style, molds.sized);
        let (quarter, sixth) = (Steps { per: Real::from_int(FINE) }, Steps { per: SIXTHS });
        let (mut rows, mut rules) = (Vec::new(), Vec::new());
        let mut cells = Vec::new();
        let mut runs = 0_usize;
        for line in lines.each() {
            let base = match (&lines, style) {
                (Lines::Single(_), Style::Gray) => Parts(i64::from(FINE)).split(down).pixel,
                (Lines::Single(_) | Lines::Stacked(_), _) => pixel(line.base),
            };
            for run in &line.runs {
                runs = runs.saturating_add(1);
                let mut letters: Vec<Vec<Strip>> = Vec::new();
                let mut span = run.ruled.map(|(_, stop)| (line.base, [run.start, stop]));
                match style {
                    Style::Fine => {
                        for spot in &run.spots {
                            letters.push(sized.fine(spot.glyph, sake_geom::Point { x: quarter.of(spot.x), y: quarter.of(line.base) }).ok_or(GdiplusCase::UndrawableLetter)?);
                        }
                    }
                    Style::Bare => {
                        for spot in &run.spots {
                            let shape = sized.bare(spot.glyph).ok_or(GdiplusCase::UndrawableLetter)?;
                            letters.push(shape.iter().map(|row| row.moved(Offset { x: pixel(spot.x), y: base })).collect());
                        }
                    }
                    Style::Split => {
                        for spot in &run.spots {
                            let at = Parts(ACROSS).split(sixth.of(spot.x));
                            let shape = sized.colored(spot.glyph, at.part).ok_or(GdiplusCase::UndrawableLetter)?;
                            letters.push(shape.rows.iter().map(|row| row.moved(Offset { x: at.pixel, y: base })).collect());
                        }
                    }
                    Style::Solid | Style::Gray | Style::Color => {
                        let parts = Parts(i64::from(style.parts()));
                        let places = if self.is_fixed() {
                            run.spots.iter().map(|spot| pixel(spot.x)).collect()
                        } else {
                            let (Strung { places, ends }, base) = self.arrange(&lines, line, run, &mut molds, (em, dots))?;
                            span = ends.map(|ends| (base, ends)).or(span.filter(|_| run.spots.is_empty()));
                            places
                        };
                        for (spot, place) in run.spots.iter().zip(places) {
                            let at = parts.split(place);
                            let rows = &molds.stamp((spot.glyph, at.part))?.rows;
                            letters.push(rows.iter().map(|row| row.moved(Offset { x: at.pixel, y: base })).collect());
                        }
                    }
                }
                match compose {
                    Compose::Over => rows.extend(plate(&letters.concat()).ok_or(GdiplusCase::OversizedText)?),
                    Compose::Copy => {
                        for letter in &letters {
                            let boxed = plate(letter).ok_or(GdiplusCase::OversizedText)?;
                            if matches!(style, Style::Solid | Style::Bare) {
                                rows.extend(copied(boxed));
                            } else {
                                let cell = boxed.first().zip(boxed.last()).map(|(top, bottom)| Edges { left: top.left, width: top.depths.len(), top: top.row, bottom: bottom.row }.cell());
                                cells.extend(boxed.iter().map(|_| cell.clone().map(|cell| Boxed { run: runs, cell })));
                                rows.extend(boxed);
                            }
                        }
                    }
                }
                if let Some((base, ends)) = span {
                    rules.extend(self.lined(self.marks, base, ends, dots));
                }
                rules.extend(self.accessed(line, run, &lines, dots));
            }
        }
        Ok(Figure { rows, rules, smooth: self.hint == Hint::Fine, cells })
    }

    /// 字の範囲を測る行。字の左の境は、描くときの位置。
    ///
    /// # 契約
    /// - 拒む: [`Text::molded`] と [`Text::arrange`] の拒むもの
    /// - 後: 行に割り付けた行だけ。詰める書体の白黒と灰色と三色の字は画素に置いた位置、他は測った幅の位置 @test(sake::guests gdiprange::the_default_host_matches_windows)
    pub(crate) fn rows(&self, size: Size, setting: Setting, dots: Real) -> Result<Vec<Row>, GdiplusCase> {
        let (lines, mut molds, em, _) = self.molded(size, setting, dots)?;
        let paced = matches!(molds.style, Style::Solid | Style::Gray | Style::Color) && !self.is_fixed();
        let mut rows = Vec::new();
        for line in lines.each() {
            let Some(mut row) = line.row.clone() else { continue };
            if paced {
                for run in &line.runs {
                    let (Strung { places, .. }, _) = self.arrange(&lines, line, run, &mut molds, (em, dots))?;
                    for (spot, place) in run.spots.iter().zip(places) {
                        let parts = Parts(i64::from(molds.style.parts()));
                        if let Some(edge) = row.edge_mut(spot.at) {
                            *edge = parts.length(place).ok_or(GdiplusCase::OversizedText)?;
                        }
                    }
                }
            }
            rows.push(row);
        }
        Ok(rows)
    }

    /// 並び `run` の、画素に置いた字の位置と、線を引く基線。
    ///
    /// # 契約
    /// - 拒む: [`Text::placed`] と [`Text::spread`] の拒むもの
    /// - 後: 字を足すだけの行は [`Text::placed`]、他は [`Text::spread`] @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    #[flux_rs::spec(fn(&Self, &Lines, &Line, &Run, &mut Molds, (Real, Real)) -> Result<(Strung, Real), GdiplusCase>)]
    pub(super) fn arrange(&self, lines: &Lines, line: &Line, run: &Run, molds: &mut Molds<'_>, (em, dots): (Real, Real)) -> Result<(Strung, Real), GdiplusCase> {
        Ok(match lines {
            Lines::Single(_) => (self.placed(run, molds, (em, dots))?, line.base),
            Lines::Stacked(_) => (self.spread(run, molds, em)?, snapped(line.base, em)),
        })
    }

    /// 字の形を作るものと、置いた行。`dots` は描く先の長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 拒む: 測っていない大きさなら `UnmeasuredLetterSize`、[`Text::single`] と [`Text::stacked`] の拒むもの
    /// - 後: 行と、形を覚える [`Molds`] と、em の画素の数と、灰色の一行の基線 (1/4 画素) @test(sake::guests gdipstr::the_default_host_matches_windows)
    pub(super) fn molded(&self, size: Size, setting: Setting, dots: Real) -> Result<(Lines, Molds<'_>, Real, i64), GdiplusCase> {
        let scaled = Scaled { size: self.ruler.size, dots };
        let em = scaled.em();
        let sized = |em: Real| {
            let ppem = u32::try_from(whole(em)).ok().filter(|ppem| (SMALLEST..=LARGEST).contains(ppem)).ok_or(GdiplusCase::UnmeasuredLetterSize)?;
            Ok(Sized { file: self.font.0, face: self.font.1, ppem, bold: self.bold, slanted: self.slanted })
        };
        let (paced, sized) = (sized(em)?, sized(scaled.hinted())?);
        // gasp は、描く先の倍率を掛ける前の大きさで決まる。表を引くだけなので、描ける大きさに限らない。
        let declared = Sized { file: self.font.0, face: self.font.1, ppem: u32::try_from(whole(self.ruler.size)).map_err(|_| GdiplusCase::UnmeasuredLetterSize)?, bold: false, slanted: false };
        let style = Style::of(self.hint, &paced, &declared, self.is_fixed());
        let most = match style {
            Style::Solid | Style::Bare => LARGEST,
            Style::Gray | Style::Fine => LARGEST_GRAY,
            Style::Split | Style::Color => LARGEST_COLOR,
        };
        if paced.ppem > most {
            return Err(GdiplusCase::UnmeasuredLetterSize);
        }
        // 作る太字と斜体は、Windows の実測と画素が合う描き方だけを描く (docs/measured/gdiplus.md)。
        let matched = match style {
            Style::Solid | Style::Bare => true,
            Style::Fine => !self.bold && matches!(self.hint, Hint::Fitted),
            // 比例の書体の斜体は、活字の並べ方でない書式で合う。活字の並べ方は字の位置が違う。
            Style::Gray | Style::Color => !self.bold && !self.format.typographic,
            Style::Split => false,
        };
        if (self.bold || self.slanted) && !matched {
            return Err(GdiplusCase::DecoratedText);
        }
        let lines = match setting {
            Setting::Summed(widths) => {
                Lines::Single(self.single(size.corner, &widths, dots)?)
            }
            Setting::Laid(laid) => {
                let [_, top, ..] = self.place.rect;
                Lines::Stacked(self.stacked(top, &laid, dots)?)
            }
        };
        let quarter = Steps { per: Real::from_int(FINE) };
        // 字を足すだけの行の灰色の字は、縦だけ画素より細かく置く。
        let (paced, down) = match (&lines, style) {
            (Lines::Single(line), Style::Gray) => (sized, quarter.of(line.base)),
            (Lines::Single(_), _) => (sized, 0),
            (Lines::Stacked(_), _) => (paced, 0),
        };
        let molds = Molds { sized, down: Parts(i64::from(FINE)).split(down).part, paced, style, held: BTreeMap::new() };
        Ok((lines, molds, em, down))
    }

    /// 等幅の書体として、字の間を詰めも広げもしないか。
    ///
    /// # 契約
    /// - 後: post の isFixedPitch か、PANOSE の bProportion が等幅なら真 @test(sake::guests gdipstr::the_default_host_matches_windows)
    pub(in crate::text) const fn is_fixed(&self) -> bool {
        let (_, face) = self.font;
        face.fixed_pitch || face.panose.proportion == MONOSPACED
    }
}
