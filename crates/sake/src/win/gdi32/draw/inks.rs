//! 塗る面の色の選び方と、ビットマップのブラシの画素の、面での値。

use crate::end::End;
use crate::guest::host_len;
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;

use super::Pixels;
use super::super::entry::transferred;
use super::super::halftone::smooth::Tones;
use super::super::surface::{Depth, Quad, Rgb, to_raw};
use super::super::tile::{self, Cells};
use super::super::{Attributes, Format, device, halftone};

/// 塗る面の、色を選ぶ形式と色表。白黒の装置のビットマップは、黒と白の 2 色の面と同じに選ぶ。
pub(super) struct Inks<'a> {
    pub depth: Depth,
    pub palette: &'a [Quad],
    /// 白黒の装置のビットマップか (面の生の値は番号でなく黒と白の色)。
    pub mono: bool,
}

impl<'a> Inks<'a> {
    /// # 契約
    /// - 後: 面 `pixels` の形式と色表。白黒の装置のビットマップは 1 ビットと黒・白の色表
    /// - 変える: なし
    pub(super) fn of(pixels: &'a Pixels) -> Inks<'a> {
        if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
            return Inks { depth: Depth::Indexed1, palette: &device::MONO_TABLE, mono: true };
        }
        Inks { depth: pixels.layout().depth(), palette: pixels.palette(), mono: false }
    }

    /// 選んだ生の値 `raw` の、面へ書く生の値。
    ///
    /// # 契約
    /// - 後: 白黒の装置のビットマップなら番号 0 が黒、他が白の 32 ビットの値。他は `raw` のまま @test(sake::guests dibdither::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub(super) const fn stored(&self, raw: u32) -> u32 {
        if !self.mono {
            return raw;
        }
        if raw == 0 { 0 } else { 0x00FF_FFFF }
    }
}

/// ビットマップのブラシ `tile` の、面 `inks` での画素の生の値。
///
/// # 契約
/// - 拒む: `transferred` の拒む色、PALETTEINDEX などの文字と背景の色なら `End`
/// - 後: 2 色の面へは [`dithered`] で白か黒にして、色表のそれに近い方の番号。ただし文字の色と背景の色が同じなら、DIB は最も近い番号、白黒のビットマップは模様の白い画素 ([`tile::Painting`] の `whites`) だけが白。他は画素ごとの `transferred` の値で、32 ビットの面へは上の 8 ビットも写す @test(sake::guests dibdither::the_default_host_matches_windows) @test(sake::guests dibnear::the_default_host_matches_windows) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 画素の値はどれでも (色表を引くか写すだけ)
#[flux_rs::spec(fn(&str, &tile::Tile, &Inks, &Attributes) -> Result<Vec<u32>, End>)]
pub(super) fn tile_cells(api: &'static str, tile: &tile::Tile, inks: &Inks<'_>, attributes: &Attributes) -> Result<Vec<u32>, End> {
    // 文字の色と背景の色が同じ DC では、2 色の面への模様も網かけにならない (guest/dibdither.golden の inks)。
    let plain = attributes.text == attributes.background;
    match &tile.cells {
        Cells::Mono(whites) if inks.mono && plain => return Ok(whites.iter().map(|white| inks.stored(u32::from(*white))).collect()),
        Cells::Color(painting) if inks.mono && plain => return Ok(painting.whites.iter().map(|white| inks.stored(u32::from(*white))).collect()),
        Cells::Mono(_) | Cells::Color(_) => {}
    }
    let words = match &tile.cells {
        Cells::Color(painting) => painting.words.clone(),
        Cells::Mono(cells) => {
            let text = Rgb::from_colorref(attributes.text).ok_or(unsupported(api, Gdi32Case::PaletteTextColor))?;
            let back = Rgb::from_colorref(attributes.background).ok_or(unsupported(api, Gdi32Case::PaletteBackgroundColor))?;
            tile::painted(cells, text, back)
        }
    };
    // 32 ビットの面へは上の 8 ビットも写す (guest/bmpmake.golden の pattern.dib32)。
    if inks.depth == Depth::Rgb32 {
        return Ok(words);
    }
    let mut colors = Vec::with_capacity(words.len());
    for word in words {
        let [blue, green, red, _] = word.to_le_bytes();
        colors.push(Rgb { red, green, blue });
    }
    let end = |color: Rgb| to_raw(color, inks.depth, inks.palette).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable));
    let (dark, light) = (end(device::BLACK)?, end(device::WHITE)?);
    if inks.depth == Depth::Indexed1 && !plain {
        return Ok(dithered(tile, &colors).into_iter().map(|white| inks.stored(if white { light } else { dark })).collect());
    }
    let mut cells = Vec::with_capacity(colors.len());
    for color in colors {
        cells.push(transferred(color, tile.depth, inks.depth, inks.palette).map_err(|case| unsupported(api, case))?);
    }
    Ok(cells)
}

/// ブラシ `tile` の色の画素 `colors` を網かけにして、白くなる画素。
///
/// # 契約
/// - 後: 画素の明るさ ([`halftone::tone`]) を [`halftone::white`] で比べる。1 ビットの模様は、比べる前に [`halftone::smooth::smoothed`] でならす @test(sake::guests dibdither::the_default_host_matches_windows) @test(sake::guests monotile::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 画素の値はどれでも (明るさにするだけ)
#[flux_rs::spec(fn(&tile::Tile, &[Rgb]) -> Vec<bool>)]
fn dithered(tile: &tile::Tile, colors: &[Rgb]) -> Vec<bool> {
    let mut levels = Vec::with_capacity(colors.len());
    let (mut darkest, mut lightest) = (u8::MAX, u8::MIN);
    for color in colors {
        let level = halftone::tone(*color, tile.depth);
        darkest = darkest.min(level);
        lightest = lightest.max(level);
        levels.push(level);
    }
    if tile.depth == Depth::Indexed1 {
        let lit: Vec<bool> = levels.iter().map(|level| *level > darkest).collect();
        levels = halftone::smooth::smoothed(&lit, host_len(tile.width), host_len(tile.height), Tones { dark: darkest, light: lightest });
    }
    let mut whites = Vec::with_capacity(levels.len());
    let (mut x, mut y) = (0u32, 0u32);
    for level in levels {
        whites.push(halftone::white(level, x, y));
        x = x.wrapping_add(1);
        if x == tile.width {
            (x, y) = (0, y.wrapping_add(1));
        }
    }
    whites
}
