//! GDI に合わせたレイアウトの、書体の並びごとの寸法。値の決め方は [`sake_dwrite_core::gdi`] にある。

use super::Dwrite;
use super::cases::DwriteCase;
use super::fonts::{BOLD, Look};
use sake_dwrite_core::place::Rise;
use super::layout::state::Compatible;
use super::measure::stretched;
use super::needs;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_dwrite_core::gdi::{Cell, Design, Grid, Hinting, Letter, Proportion, advance, line, unhinted, unhinted_natural};
use sake_gdi32::text::sysface::{Face, FontFile};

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
    ///   画素の数が 1 から 65535 の外なら `End`
    /// - 後: 画素の格子と書体の性質 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(super) fn new(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, compatible: Compatible, look: Look, size: f32, gap: bool) -> Result<Self, End> {
        let refused = || unsupported(api, DwriteCase::GdiMetrics);
        let broken = || unsupported(api, DwriteCase::BrokenFontFile);
        let [across, _, sheared, down, ..] = compatible.matrix;
        let stretch = stretched(compatible.matrix.map(f32::to_bits)).ok_or_else(refused)?;
        if sheared != 0.0 || across.to_bits() != down.to_bits() {
            return Err(refused());
        }
        let [_, _, _, between, ..] = look.row.metrics;
        if look.simulations() & BOLD != 0 || gap && between != 0 {
            return Err(refused());
        }
        let (file, index) = needs::font_file(ctx, api, look)?;
        let face = file.faces.get(index).ok_or_else(broken)?;
        let [_, leaned, ..] = compatible.matrix;
        if leaned != 0.0 && !face.fixed_pitch {
            return Err(refused());
        }
        let grid = Grid::new(size, compatible.scale, stretch).ok_or_else(refused)?;
        Ok(Fit { file, face, grid, natural: compatible.natural, index })
    }

    /// em の単位の送り幅 `units` のグリフ `glyph` の、単位の長さ。
    ///
    /// # 契約
    /// - 拒む: [`advance`] の決められない字なら `End`
    /// - 後: [`advance`] の画素の数を単位の長さにした値 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn advance(&self, api: &'static str, glyph: u16, units: u16) -> Result<f32, End> {
        let average = u16::try_from(self.face.average_width).ok().filter(|_| self.face.fixed_pitch);
        let hinting = Hinting::of(self.file, self.face, self.index, Cell { glyph, ppem: self.grid.ppem() });
        let letter = Letter { units, upm: self.face.upm, fixed_average: average, hinting, strike: self.face.has_strike(u32::from(self.grid.ppem())) };
        let off = if self.natural { unhinted(self.file, self.face, Cell { glyph, ppem: self.grid.ppem() }) } else { None };
        let pixels = match off {
            Some(off) => unhinted_natural(Proportion { units, upm: self.face.upm }, self.grid.ppem(), off),
            None => advance(letter, self.grid, self.natural),
        };
        let pixels = pixels.ok_or(unsupported(api, DwriteCase::GdiMetrics))?;
        Ok(self.grid.dips(pixels))
    }

    /// 上がりと下がり。
    ///
    /// # 契約
    /// - 拒む: 読めない VDMX の表なら `End`
    /// - 後: [`line`] の画素の数を単位の長さにした値 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn rise(&self, api: &'static str, [ascent, descent]: [u16; 2]) -> Result<Rise, End> {
        let table = self.file.table(self.index, *b"VDMX");
        let (above, below) = line(table, Design { ascent, descent, upm: self.face.upm }, self.grid).ok_or(unsupported(api, DwriteCase::BrokenFontFile))?;
        Ok(Rise { ascent: self.grid.dips(above), descent: self.grid.dips(below) })
    }
}
