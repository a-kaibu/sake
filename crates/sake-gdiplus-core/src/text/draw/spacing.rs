//! 字の位置と送り幅を決める。

use crate::cases::GdiplusCase;
use crate::text::Text;
use sake_gdiplus_rules::decoration::LaidRun;
use sake_gdiplus_rules::text::SPACE;
use sake_gdiplus_rules::text::fit::Advances;
use sake_gdiplus_rules::text::fit::Design;
use sake_gdiplus_rules::text::fit::Lengths;
use sake_gdiplus_rules::text::fit::Letter;
use sake_gdiplus_rules::text::fit::Room;
use sake_gdiplus_rules::text::fit::Side;
use sake_gdiplus_rules::text::fit::Strung;
use sake_gdiplus_rules::text::fit::pixel;
use sake_gdiplus_rules::text::fit::sampled;
use sake_gdiplus_rules::text::fit::self;
use sake_gdiplus_rules::text::pace::Paced;
use sake_gdiplus_rules::text::pace::Sides;
use sake_gdiplus_rules::text::pace::Slid;
use sake_gdiplus_rules::text::pace::Walk;
use sake_gdiplus_rules::text::pace::Walked;
use sake_gdiplus_rules::text::pace::nominal;
use sake_gdiplus_rules::text::pace::slid;
use sake_gdiplus_rules::text::spread::Cell;
use sake_gdiplus_rules::text::spread::Fit;
use sake_gdiplus_rules::text::spread::Fitted;
use sake_gdiplus_rules::text::spread::LEAST;
use sake_gdiplus_rules::text::spread::Placed;
use sake_gdiplus_rules::text::spread::Scale;
use sake_gdiplus_rules::text::spread::Slack;
use sake_gdiplus_rules::text::spread::fit_summed;
use sake_gdiplus_rules::text::spread::inner;
use sake_gdiplus_rules::text::spread::leading;
use sake_gdiplus_rules::text::spread::settled;
use sake_gdiplus_rules::text::spread::tail_counts;
use crate::text::Sign;
use sake_num::Absent;
use sake_num::OrAbsent as _;
use sake_vector::real::Real;
use super::Molds;
use super::Run;
use super::Spot;

impl Text<'_> {
    /// 並び `run` の字の、詰め方と広げ方を決める値。
    ///
    /// # 契約
    /// - 拒む: 面に空白が無ければ `AbsentGlyph`、[`Molds::stamp`] の拒むもの
    /// - 後: 空白のグリフは、印の後ろの空白と改行しない空白も @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    pub(super) fn cells(&self, run: &Run, molds: &mut Molds<'_>) -> Result<Vec<Cell>, GdiplusCase> {
        let space = self.found(SPACE)?;
        let mut cells = Vec::with_capacity(run.spots.len());
        for spot in &run.spots {
            cells.push(Cell { nominal: spot.width, untracked: spot.untracked, step: molds.stamp((spot.glyph, 0))?.step, blank: spot.glyph == space });
        }
        Ok(cells)
    }

    /// 並び `run` の右の余り。画素の 1/[`POINT`] で数える。
    ///
    /// # 契約
    /// - 拒む: [`Molds::stamp`] の拒むもの
    /// - 後: 前後の空白を除いた字を命令の決めた幅で並べたときの、送り幅の和から、最も右まで塗る字の右の端を引いた長さ。空白だけなら 0 @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    #[flux_rs::spec(fn(&Run, &[Cell], &mut Molds) -> Result<i64, GdiplusCase>)]
    pub(super) fn tail(run: &Run, cells: &[Cell], molds: &mut Molds<'_>) -> Result<i64, GdiplusCase> {
        let spots = run.spots.get(inner(cells)).absent_default(Absent::PastEnd);
        Ok(fit::tail(Self::letters(spots, molds)?))
    }

    /// 字 `spots` の形の寸法。
    ///
    /// # 契約
    /// - 拒む: [`Molds::stamp`] の拒むもの
    /// - 後: 字ごとの送り幅と墨の端 @test(sake::guests gdiptail::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    pub(super) fn letters(spots: &[Spot], molds: &mut Molds<'_>) -> Result<Vec<Letter>, GdiplusCase> {
        let mut letters = Vec::with_capacity(spots.len());
        for spot in spots {
            let stamp = molds.stamp((spot.glyph, 0))?;
            letters.push(Letter { step: stamp.step, edge: stamp.edge, near: stamp.near });
        }
        Ok(letters)
    }

    /// 字を足すだけの行の字 `spots` (両端の空白を除く) の、詰め方を決める値。`em` は em の画素の数。
    ///
    /// # 契約
    /// - 拒む: 端の字の墨が余白より外へはみ出せば `OverhangingLetter`、[`Text::letters`] の拒むもの
    /// - 後: 寄せる側の余白の画素の数に、はみ出しを足した数まで詰めずに吸う。中央はその小さい方の 2 倍
    ///   @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    pub(super) fn fit(&self, spots: &[Spot], molds: &mut Molds<'_>, em: Real) -> Result<(Fit, bool), GdiplusCase> {
        let paced = Paced { em, typographic: self.ruler.typographic };
        let (upm, scale) = (i64::from(self.ruler.cells.em), paced.scale(self.ruler.cells.em));
        // 端の字の墨が送り幅の内に残す画素の 1/16 の数。はみ出せば負。
        let letters = Self::letters(spots, molds)?;
        let design = Design { upm, scale, ppem: molds.paced.ppem };
        let mut backward = letters.clone();
        backward.reverse();
        let [left, right] = [design.reach(Side::Left, letters), design.reach(Side::Right, backward)];
        let beyond = |reach: i64| paced.beyond(reach).ok_or(GdiplusCase::OversizedText);
        let beyond = beyond(left)? || beyond(right)?;
        let limit = Sides { left: paced.room(left), right: paced.room(right) }.limit(self.place.align);
        Ok((Fit { scale, upm, limit, room: None }, beyond))
    }

    /// 字を足すだけの行の並び `run` の、字ごとの画素の列。`em` は em の、`dots` は長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる長さなら `OversizedText`、[`Text::cells`] と [`Text::fit`] の拒むもの
    /// - 後: 寄せる向きに吸った画素の数をずらして画素に丸めた始まりに、[`fit_summed`] の幅を足した列
    ///   @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    #[flux_rs::spec(fn(&Self, &Run, &mut Molds, (Real, Real)) -> Result<Strung, GdiplusCase>)]
    pub(super) fn placed(&self, run: &Run, molds: &mut Molds<'_>, (em, dots): (Real, Real)) -> Result<Strung, GdiplusCase> {
        let cells = self.cells(run, molds)?;
        let lengths = Lengths { ruler: &self.ruler, dots };
        let (mut fit, beyond) = self.fit(run.spots.get(inner(&cells)).absent_default(Absent::PastEnd), molds, em)?;
        if beyond {
            let width = nominal(&cells);
            let paced = Paced { em, typographic: self.ruler.typographic };
            let past = Self::tail(run, &cells, molds)?;
            let width = lengths.pixels(width).ok_or(GdiplusCase::OversizedText)?;
            let room = Room { ppem: molds.sized.ppem, em }.of(width, past);
            fit.room = Some(paced.padded(room.ok_or(GdiplusCase::OversizedText)?));
        }
        let Fitted { widths, absorbed } = fit_summed(&cells, fit);
        let slid = slid(i32::try_from(absorbed).map_err(|_| GdiplusCase::OversizedText)?, self.place.align);
        let row = Advances { cells: &cells, widths: &widths, origin: Slid { start: run.start, by: slid }.place(), parts: molds.style.parts() };
        row.strung(lengths).ok_or(GdiplusCase::OversizedText)
    }

    /// 行に割り付けた並び `run` の、字ごとの画素の列。`em` は em の画素の数。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる長さなら `OversizedText`、[`Text::cells`] と [`Text::tail`] の拒むもの
    /// - 後: [`settled`] の分だけずらして画素に丸めた始まりに、[`Scale::fit_laid`] の幅を足して丸めた画素を足した列 @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    #[flux_rs::spec(fn(&Self, &Run, &mut Molds, Real) -> Result<Strung, GdiplusCase>)]
    pub(super) fn spread(&self, run: &Run, molds: &mut Molds<'_>, em: Real) -> Result<Strung, GdiplusCase> {
        let cells = self.cells(run, molds)?;
        let scale = Scale { em };
        let letters = inner(&cells).len();
        let tail = sampled(Self::tail(run, &cells, molds)?).ok_or(GdiplusCase::OversizedText)?;
        let units = run.spots.iter().filter_map(|spot| match self.signs.get(spot.at) {
            Some(Sign::Plain(unit)) => Some(*unit),
            Some(Sign::Held | Sign::Mark) | None => None,
        });
        let tail = if tail_counts(self.ruler.typographic && run.first, units) { scale.units(tail) } else { 0 };
        let slack = Slack { tail, margin: if self.ruler.typographic { 0 } else { LEAST }, lead: leading(&cells) };
        let (change, shift) = settled(scale.missing(&cells), slack, Placed { align: self.place.align, first: run.first && letters > 1, last: run.last });
        let shift = i32::try_from(shift).map_err(|_| GdiplusCase::OversizedText)?;
        let paced = Paced { em, typographic: self.ruler.typographic };
        let slid = paced.length(i64::from(shift)).ok_or(GdiplusCase::OversizedText)?;
        let from = Slid { start: run.start, by: slid }.place();
        let walk = Walk { pixel: pixel(from), parts: molds.style.parts(), ruled: run.ruled.map(|(count, _)| count).absent(Absent::Unset, 0) };
        let widths = scale.fit_laid(&cells, change);
        let Walked { places, ruled: ruled_width } = walk.walk(scale, &widths).ok_or(GdiplusCase::OversizedText)?;
        let long = |units: i64| paced.length(units).ok_or(GdiplusCase::OversizedText);
        let ends = match run.ruled {
            Some((_, stop)) => {
                let fitted = if ruled_width > 0 { Some(long(ruled_width)?) } else { None };
                LaidRun { last: run.last, letters, from, measured: Slid { start: stop, by: slid }.place(), fitted }.ends()
            }
            None => None,
        };
        Ok(Strung { places, ends })
    }
}
