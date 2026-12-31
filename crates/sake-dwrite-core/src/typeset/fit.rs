//! GDI に合わせたレイアウトの、書体の並びごとの寸法。値の決め方は [`crate::gdi`] にある。

use sake_font::sysface::{Face, FontFile};
use sake_winapi::step::Halt;

use super::refused;
use crate::cases::DwriteCase;
use crate::faces::calls::file_of;
use crate::fonts::Look;
use crate::matching::BOLD;
use crate::gdi::{Cell, Design, Grid, Hinting, Letter, Proportion, advance, line, unhinted, unhinted_natural, whole};
use crate::layout::state::Compatible;
use crate::measure::stretched;
use crate::place::Rise;

/// 一つの書体と大きさの、GDI に合わせた寸法の元。
pub(super) struct Fit<'a> {
    file: &'a FontFile,
    face: &'a Face,
    grid: Grid,
    natural: bool,
    index: usize,
}

impl<'a> Fit<'a> {
    /// 合わせ方 `compatible` の、書体 `look` の大きさ `size` の寸法の元。`gap` は行の間を含むか。
    ///
    /// # 契約
    /// - 拒む: 書体のファイルが無いか読めない、行の倍率が x と y で違う行列か m21 のある行列、可変幅の書体の m12 のある行列、太く模倣した書体、行の間のある書体の行の間を含む指定、
    ///   画素の数が 1 から 65535 の外なら 拒む理由
    /// - 後: 画素の格子と書体の性質 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn new(files: &'a [FontFile], compatible: Compatible, look: Look, size: f32, gap: bool) -> Result<Self, Halt> {
        let strange = || refused(DwriteCase::GdiMetrics);
        let broken = || refused(DwriteCase::BrokenFontFile);
        let [across, _, sheared, down, ..] = compatible.matrix;
        let stretch = stretched(compatible.matrix.map(f32::to_bits)).ok_or_else(strange)?;
        if sheared != 0.0 || across.to_bits() != down.to_bits() {
            return Err(strange());
        }
        let [_, _, _, between, ..] = look.row.metrics;
        if look.simulations() & BOLD != 0 || gap && between != 0 {
            return Err(strange());
        }
        let (file, index) = file_of(files, look)?;
        let face = file.faces.get(index).ok_or_else(broken)?;
        let [_, leaned, ..] = compatible.matrix;
        if leaned != 0.0 && !face.fixed_pitch {
            return Err(strange());
        }
        let grid = Grid::new(size, compatible.scale, stretch).ok_or_else(strange)?;
        Ok(Fit { file, face, grid, natural: compatible.natural, index })
    }

    /// em の単位の送り幅 `units` のグリフ `glyph` の、単位の長さ。
    ///
    /// # 契約
    /// - 拒む: [`advance`] の決められない字なら 拒む理由
    /// - 後: [`advance`] の画素の数を単位の長さにした値 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn advance(&self, glyph: u16, units: u16) -> Result<f32, Halt> {
        let average = u16::try_from(self.face.average_width).ok().filter(|_| self.face.fixed_pitch);
        let hinting = Hinting::of(self.file, self.face, self.index, Cell { glyph, ppem: self.grid.ppem() }, self.natural);
        let letter = Letter { units, upm: self.face.upm, fixed_average: average, hinting, strike: self.face.has_strike(u32::from(self.grid.ppem())) };
        let off = if self.natural { unhinted(self.file, self.face, Cell { glyph, ppem: self.grid.ppem() }) } else { None };
        let pixels = match off {
            Some(off) => unhinted_natural(Proportion { units, upm: self.face.upm }, self.grid.ppem(), off),
            None => advance(letter, self.grid, self.natural),
        };
        let pixels = pixels.ok_or_else(|| refused(DwriteCase::GdiMetrics))?;
        Ok(self.grid.dips(pixels))
    }

    /// 詰め幅の設計の単位の数 `design` の、画素に丸めた単位の長さ。
    ///
    /// # 契約
    /// - 拒む: 画素の数が 16 ビットに収まらなければ 拒む理由
    /// - 後: 画素の数 (半分は大きい方) の単位の長さ @test(sake::guests dwkern::the_default_host_matches_windows)
    pub(super) fn kern(&self, design: i16) -> Result<f32, Halt> {
        let strange = || refused(DwriteCase::GdiMetrics);
        let pixels = (f32::from(design) * f32::from(self.grid.ppem()) / f32::from(self.face.upm) + 0.5).floor();
        let count = whole(pixels.abs()).ok_or_else(strange)?;
        Ok(if pixels < 0.0 { -self.grid.dips(count) } else { self.grid.dips(count) })
    }

    /// 上がりと下がり。
    ///
    /// # 契約
    /// - 拒む: 読めない VDMX の表なら 拒む理由
    /// - 後: [`line`] の画素の数を単位の長さにした値 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn rise(&self, [ascent, descent]: [u16; 2]) -> Result<Rise, Halt> {
        let table = self.file.table(self.index, *b"VDMX");
        let (above, below) = line(table, Design { ascent, descent, upm: self.face.upm }, self.grid).ok_or_else(|| refused(DwriteCase::BrokenFontFile))?;
        Ok(Rise { ascent: self.grid.dips(above), descent: self.grid.dips(below) })
    }
}
