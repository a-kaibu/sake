//! 面の字一つの、GDI に合わせた送り幅の画素の数。

use sake_font::sysface::{Face, FontFile};

use super::{Cell, Grid, Hinting, Letter, Proportion, advance, unhinted, unhinted_natural};

/// 機械のフォントの面一つ。
#[derive(Clone, Copy)]
pub struct Faced<'a> {
    /// ファイル。
    pub file: &'a FontFile,
    /// 面。
    pub face: &'a Face,
    /// ファイルの中の面の番号。
    pub index: usize,
}

/// 送り幅を求める字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    /// グリフの番号。
    pub glyph: u16,
    /// em の単位の送り幅。
    pub units: u16,
}

/// 面 `on` の字 `sent` の、格子 `grid` の送り幅の画素の数。
///
/// # 契約
/// - 拒む: [`advance`] の決められない字なら `None`
/// - 後: 命令を持たない自然な測り方の字は [`unhinted_natural`]、他は [`advance`] @test(tests::a_letter_takes_the_advance_of_its_face) @test(sake::guests dwgdilay::the_default_host_matches_windows) @test(sake::guests dwgca::the_default_host_matches_windows)
#[must_use]
pub fn letter_pixels(on: Faced<'_>, grid: Grid, natural: bool, Sent { glyph, units }: Sent) -> Option<u16> {
    let Faced { file, face, index } = on;
    let ppem = grid.ppem();
    if let Some(off) = if natural { unhinted(file, face, Cell { glyph, ppem }) } else { None } {
        return unhinted_natural(Proportion { units, upm: face.upm }, ppem, off);
    }
    let average = u16::try_from(face.average_width).ok().filter(|_| face.fixed_pitch);
    let hinting = Hinting::of(file, face, index, Cell { glyph, ppem }, natural);
    let letter = Letter { units, upm: face.upm, fixed_average: average, hinting, strike: face.has_strike(u32::from(ppem)) };
    advance(letter, grid, natural)
}
