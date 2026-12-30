//! 面の字の命令を実行して、輪郭と送り幅を求める。

use super::super::bytecode::{Compatible, Machine, Ppem, Program, Raster, Set};
use super::super::cleartype::Point;
use super::super::strike::StrikeError;
use super::super::ttf::{composite, tables_at};
use super::{Face, FontFile, Hinted, Written};
use sake_num::{Absent, OrAbsent as _};

/// 字の線の太さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// 面のまま。
    Plain,
    /// GDI の太字の合成。
    Emboldened,
}

/// 命令を実行するときの描画の方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    /// 白黒の描画。
    Bilevel,
    /// ClearType の描画。
    ClearType,
}

/// 太字の合成で、大きさを掛けただけの送り幅に足す em の単位の数。
const EMBOLDENED_UNITS: i64 = 40;

impl FontFile {
    /// 面 `face` の prep が、em が `ppem` 画素の大きさのグリフの命令を止めるか。
    ///
    /// # 契約
    /// - 拒む: 目録か表を読めないか、fpgm と prep を実行できなければ `None`
    /// - 後: INSTCTRL がグリフの命令を止めれば真 @test(the_fonts_of_windows_turn_their_programs_off_below_9_pixels)
    #[must_use]
    pub fn inhibits_instructions(&self, face: &Face, ppem: u16) -> Option<bool> {
        let size = Ppem { wide: u32::from(ppem), tall: u32::from(ppem) };
        Some(self.machine(face, size, Set::Whole, Raster::Bilevel)?.inhibits_glyph_programs())
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの命令を実行した輪郭と、細い所の標本の補い方。
    ///
    /// # 契約
    /// - 拒む: 目録を読めないか、[`FontFile::program`] か [`FontFile::sides`] の拒むグリフか、[`Machine`] の拒む命令なら `None`
    /// - 後: 輪郭ごとの点と、命令の決めた送り幅。長さ 0 のグリフは輪郭なし @test(the_hinted_outline_is_that_of_freetype) @test(sake::guests japan::kanawidth::the_japanese_host_matches_windows)
    #[must_use]
    pub fn hinted(&self, face: &Face, glyph: u16, size: Ppem) -> Option<Hinted> {
        let Written { left, contours, code } = self.program(face, glyph)?;
        let sides = self.sides(face, glyph, left)?;
        let mut machine = self.machine(face, size, Set::Drawn, Raster::Bilevel)?;
        let contours = machine.fit(&contours, sides, code)?;
        Some(Hinted { contours, dropout: machine.dropout()?, advance: machine.advance()? })
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの、描画の方式 `run` の命令を実行した輪郭だけ。
    /// 送り幅の始まりを横の 0 に置く。画素を塗らない測り方 (字の三つの幅) は、細い所の標本の補い方 ([`FontFile::hinted`] が要る) が
    /// 何でも測れる。複合のグリフも実行する。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::fitted_glyph`] の拒むグリフ、ClearType で送り幅の決まらないグリフ、座標が溢れるものは `None`
    /// - 後: 輪郭ごとの点 @test(a_measured_outline_has_the_same_shape_in_both_runs) @test(sake::guests abcwest::the_default_host_matches_windows)
    #[must_use]
    pub fn fitted(&self, face: &Face, glyph: u16, size: Ppem, run: Run) -> Option<Vec<Vec<Point>>> {
        let raster = match run {
            Run::Bilevel => Raster::Bilevel,
            Run::ClearType => self.cleartype_run(face, glyph, size, Stroke::Plain)?.1,
        };
        let mut machine = self.machine(face, size, Set::Whole, raster)?;
        self.shifted_to_origin(face, &mut machine, glyph)
    }

    /// 太さ `stroke` の ClearType の実行の、白黒の描画の送り幅と描画の方式。
    fn cleartype_run(&self, face: &Face, glyph: u16, size: Ppem, stroke: Stroke) -> Option<(u16, Raster)> {
        let record = self.record(face, glyph)?;
        let left = if record.starts_with(&[0xFF, 0xFF]) { composite(record)?.left } else { self.program(face, glyph)?.left };
        let [start, end] = self.sides(face, glyph, left)?;
        let (wider, pixels) = match stroke {
            Stroke::Plain => (0, 0),
            Stroke::Emboldened => (EMBOLDENED_UNITS, 1),
        };
        let advance = self.instructed_advance(face, glyph, size)?.checked_add(pixels)?;
        let linear = Compatible::linear(end.checked_sub(start)?.checked_add(wider)?, size, face.upm)?;
        Some((advance, Raster::ClearType(Compatible::of(linear, advance)?)))
    }

    /// `machine` でグリフ `glyph` の命令を実行し、送り幅の始まりを横の 0 に置いた輪郭。
    fn shifted_to_origin<'a>(&'a self, face: &Face, machine: &mut Machine<'a>, glyph: u16) -> Option<Vec<Vec<Point>>> {
        let mut contours = self.fitted_glyph(face, machine, glyph, 0)?;
        let [origin, _] = machine.ends_of_advance()?;
        for point in contours.iter_mut().flatten() {
            point.x = point.x.checked_sub(origin)?;
        }
        Some(contours)
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの灰色の滑らかさの描画の命令を実行した輪郭と、細い所の標本の補い方。
    /// 送り幅は白黒の描画の幅で、輪郭は送り幅の始まりを横の 0 に置く。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::hinted`] と [`FontFile::instructed_advance`] の拒むものなら `None`
    /// - 後: 灰色の実行の輪郭と、白黒の描画の送り幅 @test(sake::guests glyphindex::the_default_host_matches_windows)
    #[must_use]
    pub fn gray_hinted(&self, face: &Face, glyph: u16, size: Ppem) -> Option<Hinted> {
        let advance = self.instructed_advance(face, glyph, size)?;
        let mut machine = self.machine(face, size, Set::Whole, Raster::Grayscale)?;
        self.placed(face, &mut machine, glyph, advance)
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの ClearType の描画の命令を実行した輪郭と、細い所の標本の補い方。
    /// 送り幅は白黒の描画の幅 ([`FontFile::instructed_advance`]) で、輪郭は送り幅の始まりを横の 0 に置く。
    /// 太字 ([`Stroke::Emboldened`]) は、描画の幅を 1 画素、大きさを掛けただけの送り幅を [`EMBOLDENED_UNITS`] だけ広げて実行する。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::hinted`] と [`FontFile::instructed_advance`] の拒むものなら `None`
    /// - 後: ClearType の実行の輪郭と、白黒の描画の送り幅 @test(sake::guests shellglyphs::the_default_host_matches_windows)
    #[must_use]
    pub fn cleartype_hinted(&self, face: &Face, glyph: u16, size: Ppem, stroke: Stroke) -> Option<Hinted> {
        let (advance, raster) = self.cleartype_run(face, glyph, size, stroke)?;
        let mut machine = self.machine(face, size, Set::Whole, raster)?;
        self.placed(face, &mut machine, glyph, advance)
    }

    /// `machine` でグリフ `glyph` の命令を実行し、送り幅の始まりを横の 0 に置いた輪郭。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::fitted_glyph`] の拒むグリフか、座標が溢れれば `None`
    /// - 後: 輪郭と補い方と、渡した送り幅 `advance` @test(sake::guests shellglyphs::the_default_host_matches_windows)
    fn placed<'a>(&'a self, face: &Face, machine: &mut Machine<'a>, glyph: u16, advance: u16) -> Option<Hinted> {
        let contours = self.shifted_to_origin(face, machine, glyph)?;
        Some(Hinted { contours, dropout: machine.dropout()?, advance: i32::from(advance) })
    }

    /// 面 `face` のグリフ `glyph` の、em が `size` 画素の大きさの、DirectWrite の自然な測り方の命令を実行した送り幅 (1/64 画素)。
    ///
    /// CI の Windows の Segoe UI と Microsoft Sans Serif の 1 から 128 画素の全グリフで、この値を 1/12 画素を経て画素に丸めたものが
    /// IDWriteFontFace::GetGdiCompatibleGlyphMetrics (useGdiNatural) の幅と同じになる。埋め込みのビットマップのある大きさは扱わない
    /// (呼ぶ側が classic の幅を使う)。
    ///
    /// # 契約
    /// - 拒む: グリフか表を読めないか、命令を実行できないか、送り幅が負なら `None`
    /// - 後: [`Raster::Natural`] の実行の後の送り幅の両端の間隔 @test(the_natural_advances_are_those_of_windows)
    #[must_use]
    pub fn natural_instructed_advance(&self, face: &Face, glyph: u16, size: Ppem) -> Option<u32> {
        let mut machine = self.machine(face, size, Set::Whole, Raster::Natural)?;
        self.fitted_glyph(face, &mut machine, glyph, 0)?;
        let [start, end] = machine.ends_of_advance()?;
        u32::try_from(end.checked_sub(start)?).ok()
    }

    /// 面 `face` の、命令の集まり `set` を実行する em が `size` 画素の大きさの機械。
    pub(super) fn machine(&self, face: &Face, size: Ppem, set: Set, raster: Raster) -> Option<Machine<'_>> {
        let tables = tables_at(&self.bytes, face.directory)?;
        // 命令と CVT の表は無くてもよく、無ければ空と同じ (OpenType の仕様の Optional Tables)。
        let part = |tag| tables.get(tag).map(|table| table.bytes).absent(Absent::NotFound, &[][..]);
        let (functions, prepare, controls) = (part(*b"fpgm"), part(*b"prep"), part(*b"cvt "));
        let maxp = tables.get(*b"maxp")?.bytes;
        let limit = |at: usize| Some(u16::from_be_bytes(*maxp.get(at..)?.first_chunk()?));
        let program = Program { functions, prepare, controls, twilight: limit(16)?, storage: limit(18)?, set };
        Machine::prepared(program, face.upm, size, raster)
    }

    /// 面 `face` のグリフ `glyph` の、em が `ppem` 画素の大きさの命令が決める送り幅の画素の数 (GDI の白黒の描画の幅)。
    ///
    /// 表 hdmx の記録、次に表 LTSH がその大きさから比例すると書くグリフは比例、どちらも無ければ命令を実行する (記録は LTSH より先:
    /// 50 画素の Segoe UI の「'」「H」「X」は比例と 1 画素違う記録の値になる)。
    ///
    /// Windows 実機 (guest/dwgdiseg.golden)。ビットマップは MS PGothic の一部のかなで比例の幅と違う。
    ///
    /// # 契約
    /// - 拒む: 表か輪郭を読めないか、命令を実行できなければ `None`
    /// - 後: hdmx・LTSH・埋め込みのビットマップ・命令の順で決まる送り幅 @test(the_instructed_advances_agree_with_the_device_table) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn instructed_advance(&self, face: &Face, glyph: u16, size: Ppem) -> Option<u16> {
        let ppem = u16::try_from(size.tall).ok()?;
        if let Some(width) = self.device_advance(face, glyph, u32::from(ppem)) {
            return Some(u16::from(width));
        }
        if self.linear_from(face, glyph).is_some_and(|from| u16::from(from) <= ppem) {
            let advance = u64::from(*face.advances.get(usize::from(glyph)).or_else(|| face.advances.last())?);
            let twice = advance.checked_mul(u64::from(ppem))?.checked_mul(2)?.checked_add(u64::from(face.upm))?;
            return u16::try_from(twice.checked_div(u64::from(face.upm).checked_mul(2)?)?).ok();
        }
        if let Some(strikes) = face.bitmaps.and_then(|index| self.strikes.get(index)) {
            match strikes.dots(u32::from(ppem), glyph) {
                Ok(dots) => return Some(u16::from(dots.advance)),
                Err(StrikeError::NoStrike | StrikeError::NoGlyph) => {}
                Err(StrikeError::Unreadable) => return None,
            }
        }
        let mut machine = self.machine(face, size, Set::Whole, Raster::Bilevel)?;
        self.fitted_glyph(face, &mut machine, glyph, 0)?;
        u16::try_from(machine.advance()?).ok()
    }

    /// グリフ `glyph` の命令を `machine` で実行した輪郭。複合のグリフは部品を先に実行して置き、全体の命令を実行する。
    pub(super) fn fitted_glyph<'a>(&'a self, face: &Face, machine: &mut Machine<'a>, glyph: u16, depth: usize) -> Option<Vec<Vec<Point>>> {
        let bytes = self.record(face, glyph)?;
        if bytes.get(..2).is_some_and(|count| count == [0xFF, 0xFF]) {
            return self.fitted_composite(face, machine, glyph, depth);
        }
        let Written { left, contours, code } = self.program(face, glyph)?;
        let sides = self.sides(face, glyph, left)?;
        machine.fit(&contours, sides, code)
    }

    /// 複合のグリフ。USE_MY_METRICS の部品があれば、送り幅の両端はその部品の実行の後の値。
    fn fitted_composite<'a>(&'a self, face: &Face, machine: &mut Machine<'a>, glyph: u16, depth: usize) -> Option<Vec<Vec<Point>>> {
        (depth < 8).then_some(())?;
        let bytes = self.record(face, glyph)?;
        let composite = composite(bytes)?;
        let mut contours = Vec::new();
        let mut metrics = None;
        for part in &composite.parts {
            let fitted = self.fitted_glyph(face, machine, part.glyph, depth.checked_add(1)?)?;
            if part.own_metrics {
                metrics = Some(machine.ends_of_advance()?);
            }
            contours.extend(machine.placed(fitted, part)?);
        }
        let sides = self.sides(face, glyph, composite.left)?;
        machine.join(&contours, sides, metrics, composite.code)
    }
}

#[cfg(test)]
mod tests;
