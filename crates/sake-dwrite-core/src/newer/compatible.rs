//! IDWriteFontFace1 の、GDI に合わせた字の送り幅と書体の寸法。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Glyphs, METRICS1, broken, designed, file_of, metrics1};
use crate::cases::DwriteCase;
use crate::faces::calls::{known_glyph, matrix_at, sized};
use crate::fonts::Look;
use crate::gdi::{Faced, Grid, Sent, letter_pixels};
use crate::matching::BOLD;
use crate::measure::{Sizing, Unsnapped, gdi_metrics, gdi_places, stretched};

const S_OK: u32 = 0;
const E_INVALIDARG: u32 = 0x8007_0057;
/// 大きさと比の積がこれより小さいと、画素の数が 0 になる。
const HALF: f32 = 0.5;

/// 横の向きの倍率。軸に沿わない行列 (回転とせん断) と有限でない倍率は `None`。
///
/// # 契約
/// - 後: 軸に沿う行列の横の倍率の大きさ @test(tests::only_axis_aligned_matrices_have_a_width_scale) @test(sake::guests dwgca::the_default_host_matches_windows)
#[must_use]
pub fn across([m11, m12, m21, _]: [f32; 4]) -> Option<f32> {
    (m12 == 0.0 && m21 == 0.0 && m11.is_finite()).then_some(m11.abs())
}

/// 画素の数と、書体の em の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted {
    /// 画素の数。
    pub pixels: u16,
    /// em の単位。
    pub upm: u16,
}

/// `ppem` 画素の em の大きさの `counted` の画素の数の、em の単位の数 (半分は上へ)。
///
/// # 契約
/// - 拒む: 0 画素の大きさと溢れる値なら `None`
/// - 後: 画素の数 × em の単位 ÷ `ppem` を丸めた数 @test(tests::pixels_come_back_in_design_units)
#[must_use]
pub fn design_units(Counted { pixels, upm }: Counted, ppem: u16) -> Option<u32> {
    let twice = u64::from(pixels).checked_mul(u64::from(upm))?.checked_mul(2)?.checked_add(u64::from(ppem))?;
    u32::try_from(twice.checked_div(u64::from(ppem).checked_mul(2)?)?).ok()
}

/// 引数の並び: 実体、大きさ、画素の比、行列、自然な測り方か、横向きか、グリフの数、番号の並び、書き出し先。
type Advanced = (ComObject, SingleBits, SingleBits, Va, Bool32, Bool32, DataLength, Va, Va);

/// 字の大きさと画素の比と横の倍率の格子の、グリフ `wanted` の送り幅 (em の単位)。
fn advances(glyphs: &Glyphs<'_>, look: Look, grid: Grid, natural: bool, wanted: &[u16]) -> Result<Vec<u32>, Halt> {
    let strange = || Halt::Refused(DwriteCase::CompatibleAdvance.into());
    let (file, index) = file_of(glyphs.files, look)?;
    let face = file.faces.get(index).ok_or_else(broken)?;
    let on = Faced { file, face, index };
    // GDI の太字の模倣は、どの字も 1 画素広い。
    let bold = u16::from(look.simulations() & BOLD != 0);
    let mut words = Vec::with_capacity(wanted.len());
    for &glyph in wanted {
        let units = file.extent(index, glyph).ok_or_else(broken)?.width;
        let pixels = letter_pixels(on, grid, natural, Sent { glyph, units }).and_then(|pixels| pixels.checked_add(bold)).ok_or_else(strange)?;
        words.push(design_units(Counted { pixels, upm: face.upm }, grid.ppem()).ok_or_else(strange)?);
    }
    Ok(words)
}

/// IDWriteFontFace1::GetGdiCompatibleGlyphAdvances。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。横向きの送り幅、軸に沿わない行列、書体の命令で決まらない字。読み書きできない並びは access violation。
///
/// # 契約
/// - 後: 数が 0 なら何もせず S_OK。番号の並びが NULL か、大きさが負か非数か、比が正でなければ、送り幅を 0 にして E_INVALIDARG。画素の数が 0 になる大きさは 0 を書いて S_OK。他は画素に合わせた送り幅を em の単位で書いて S_OK @test(tests::compatible_advances_answer_in_design_units) @test(sake::guests dwgca::the_default_host_matches_windows)
pub fn get_gdi_compatible_glyph_advances(mut glyphs: Glyphs<'_>, (this, em, ratio, transform, Bool32(natural), Bool32(sideways), DataLength(count), indices, out): Advanced) -> Result<Answer, Halt> {
    let look = glyphs.table.face(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    if count == 0 {
        return Ok(Answer::new(S_OK));
    }
    let (size, scale) = (f32::from_bits(em.0), f32::from_bits(ratio.0));
    let valid = indices.get() != 0 && size >= 0.0 && scale > 0.0;
    let across = if transform.get() == 0 {
        Some(1.0)
    } else {
        let [m11, m12, m21, m22, ..] = matrix_at(&mut glyphs, transform)?.map(f32::from_bits);
        across([m11, m12, m21, m22])
    };
    let zeros = |glyphs: &mut Glyphs<'_>, status| {
        glyphs.guest.write(out, &vec![0; sized(count, 4)?])?;
        Ok(Answer::new(status))
    };
    if !valid {
        return zeros(&mut glyphs, E_INVALIDARG);
    }
    let strange = || Halt::Refused(DwriteCase::CompatibleAdvance.into());
    let across = across.ok_or_else(strange)?;
    if size * scale * across < HALF {
        return zeros(&mut glyphs, S_OK);
    }
    if sideways != 0 {
        return Err(strange());
    }
    let grid = Grid::new(size, scale, across).ok_or_else(strange)?;
    let read = glyphs.guest.read_vec(indices, sized(count, 2)?)?;
    let glyph_count = file_of(glyphs.files, look).map(|_| look.row.glyphs)?;
    let wanted: Vec<u16> = read.as_chunks().0.iter().map(|pair| known_glyph(u16::from_le_bytes(*pair), glyph_count)).collect();
    let bytes: Vec<u8> = advances(&glyphs, look, grid, natural != 0, &wanted)?.into_iter().flat_map(u32::to_le_bytes).collect();
    glyphs.guest.write(out, &bytes)?;
    Ok(Answer::new(S_OK))
}

/// 書体 `look` の、画素に合わせた DWRITE_FONT_METRICS1。大きさと比が正でなければ `None`。
fn snapped(glyphs: &Glyphs<'_>, look: Look, sizing: Sizing, stretch: f32) -> Result<Option<[u8; METRICS1]>, Halt> {
    let from = designed(glyphs.files, look)?;
    let (file, index) = file_of(glyphs.files, look)?;
    let fitted = match gdi_metrics(from.design, sizing, stretch, file.table(index, *b"VDMX")) {
        Ok(fitted) => fitted,
        Err(Unsnapped::Sizing) => return Ok(None),
        Err(Unsnapped::Table) => return Err(broken()),
    };
    let mut bytes = metrics1(from);
    let [unit, ..] = from.design;
    let mut places = [0_u16; 12];
    for (into, word) in places.iter_mut().zip(bytes.as_chunks::<2>().0.iter().skip(10)) {
        *into = u16::from_le_bytes(*word);
    }
    let places = gdi_places(places, unit, sizing, stretch);
    let words = fitted.into_iter().chain(places);
    for (into, word) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(words) {
        *into = word.to_le_bytes();
    }
    Ok(Some(bytes))
}

/// IDWriteFontFace1::GetGdiCompatibleMetrics。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。読めない行列と書けない出力先は access violation。
///
/// # 契約
/// - 後: 画素に合わせた 48 バイトの寸法を書いて S_OK。大きさか比が 0 より大きくないか、行列が NaN を含めば全て 0 を書いて E_INVALIDARG @test(tests::compatible_metrics_snap_every_word) @test(sake::guests dwgca::the_default_host_matches_windows)
pub fn get_gdi_compatible_metrics1(mut glyphs: Glyphs<'_>, (this, em, ratio, transform, out): (ComObject, SingleBits, SingleBits, Va, Va)) -> Result<Answer, Halt> {
    let look = glyphs.table.face(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    let stretch = if transform.get() == 0 { Some(1.0) } else { stretched(matrix_at(&mut glyphs, transform)?) };
    let bytes = match stretch {
        Some(stretch) => snapped(&glyphs, look, Sizing { em: em.0, ratio: ratio.0 }, stretch)?,
        None => None,
    };
    let status = if bytes.is_some() { S_OK } else { E_INVALIDARG };
    glyphs.guest.write(out, &bytes.absent(Absent::Omitted, [0; METRICS1]))?;
    Ok(Answer::new(status))
}

#[cfg(test)]
mod tests;
