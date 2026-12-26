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
use sake_dwrite_core::gdi::{Grid, Hinting, Letter, Measured, MeasuredFace, advance, line};
use sake_gdi32::text::Ppem;
use sake_gdi32::text::sysface::{Face, FontFile};

/// gasp の GASP_GRIDFIT。
const GRIDFIT: u16 = 1;

/// 一つの書体と大きさの、GDI に合わせた寸法の元。
pub(super) struct Fit<'a> {
    file: &'a FontFile,
    face: &'a Face,
    grid: Grid,
    natural: bool,
    device_widths: bool,
    /// 自然な測り方の幅を測った書体なら、それ。
    measured: Option<MeasuredFace>,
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
        let device_widths = file.table(index, *b"hdmx").is_some();
        let grid = Grid::new(size, compatible.scale, stretch).ok_or_else(refused)?;
        let measured = MeasuredFace::named(&face.english).filter(|_| face.weight == 400);
        Ok(Fit { file, face, grid, natural: compatible.natural, device_widths, measured, index })
    }

    /// 自然な測り方を測った書体のグリフ `glyph`。
    ///
    /// # 契約
    /// - 後: 測った書体だけ、この大きさの gasp の格子への合わせを添える @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    fn measured(&self, glyph: u16) -> Option<Measured> {
        let gridfit = self.face.behavior(u32::from(self.grid.ppem())).is_some_and(|behavior| behavior & GRIDFIT != 0);
        self.measured.map(|face| Measured { face, glyph, gridfit })
    }

    /// em の単位の送り幅 `units` のグリフ `glyph` の、単位の長さ。
    ///
    /// # 契約
    /// - 拒む: [`advance`] の決められない字なら `End`
    /// - 後: [`advance`] の画素の数を単位の長さにした値 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn advance(&self, api: &'static str, glyph: u16, units: u16) -> Result<f32, End> {
        let average = u16::try_from(self.face.average_width).ok().filter(|_| self.face.fixed_pitch);
        let hinting = if self.device_widths { Hinting::Instructed {
            classic: self.file.instructed_advance(self.face, glyph, Ppem { wide: u32::from(self.grid.ppem()), tall: u32::from(self.grid.ppem()) }),
            natural: self.measured(glyph),
        } } else {
            match self.measured(glyph) {
                Some(measured) => Hinting::Outline(measured),
                None => Hinting::Scaled,
            }
        };
        let letter = Letter { units, upm: self.face.upm, fixed_average: average, hinting, strike: self.face.has_strike(u32::from(self.grid.ppem())) };
        let pixels = advance(letter, self.grid, self.natural).ok_or(unsupported(api, DwriteCase::GdiMetrics))?;
        Ok(self.grid.dips(pixels))
    }

    /// 上がりと下がり。
    ///
    /// # 契約
    /// - 拒む: 読めない VDMX の表なら `End`
    /// - 後: [`line`] の画素の数を単位の長さにした値 @test(sake::guests dwgdilay::the_default_host_matches_windows)
    pub(super) fn rise(&self, api: &'static str, [ascent, descent]: [u16; 2]) -> Result<Rise, End> {
        let table = self.file.table(self.index, *b"VDMX");
        let (above, below) = line(table, [ascent, descent], self.face.upm, self.grid).ok_or(unsupported(api, DwriteCase::BrokenFontFile))?;
        Ok(Rise { ascent: self.grid.dips(above), descent: self.grid.dips(below) })
    }
}
