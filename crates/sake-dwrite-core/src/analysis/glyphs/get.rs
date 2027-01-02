//! IDWriteTextAnalyzer::GetGlyphs。

use sake_winapi::args::{Bool32, ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::shape::{Shaped, shaped};
use super::{Asked, E_INVALIDARG, INSUFFICIENT, S_OK, tag_of};
use crate::analysis::numbers::rules::Digits;
use crate::cases::DwriteCase;
use crate::faces::calls::{Glyphs, broken, file_of, sized};

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

/// 呼び出し元の単位の並び。
pub(super) fn units_of(glyphs: &mut Glyphs<'_>, text: Va, length: u32) -> Result<Vec<u16>, Halt> {
    let bytes = glyphs.guest.read_vec(text, sized(length, 2)?)?;
    Ok(bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
}

/// 番号 `asked` の分析の用字系の番号と、活字の特徴の有無を確かめる。
pub(super) fn script_of(glyphs: &mut Glyphs<'_>, asked: Asked) -> Result<u16, Halt> {
    if asked.features.get() != 0 || asked.ranges != 0 {
        return Err(refused(DwriteCase::TypographicFeatures));
    }
    let bytes = glyphs.guest.read_vec(asked.script, 2)?;
    bytes.first_chunk().map(|bytes| u16::from_le_bytes(*bytes)).ok_or_else(broken)
}

fn words(glyphs: &mut Glyphs<'_>, out: Va, values: &[u16]) -> Result<(), Halt> {
    let bytes: Vec<u8> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
    glyphs.guest.write(out, &bytes)?;
    Ok(())
}

/// 引数: 分析器、文章、単位の数、書体、横向き、右から左、用字系、地域、数字の置き換え、活字の特徴、特徴の範囲の長さ、範囲の数、
/// グリフの上限、まとまりの対応、単位の性質、グリフの番号、グリフの性質、グリフの数。
pub type Args = (ComObject, Va, DataLength, ComObject, Bool32, Bool32, Va, Va, ComObject, Va, Va, DataLength, DataLength, Va, Va, Va, Va, Va);

/// IDWriteTextAnalyzer::GetGlyphs。
///
/// # Errors
/// 実体でないポインタ。横向き、活字の特徴、数字の置き換え、規則を測っていない用字系の書体が持つ文字。読めない書体のファイル。読み書き
/// できない並びは access violation。
///
/// # 契約
/// - 後: 文章か書体か用字系が NULL なら E_INVALIDARG。上限が単位の数より少なければ数に 0 を書いて E_NOT_SUFFICIENT_BUFFER。他は並びと数を書いて S_OK @test(sake::guests dwglyphs::the_default_host_matches_windows)
pub fn get_glyphs(mut glyphs: Glyphs<'_>, args: Args) -> Result<Answer, Halt> {
    let (_, text, DataLength(length), face, sideways, rtl, script, _, numbers, features, _, DataLength(ranges), DataLength(max), clusters, units, indices, traits, count) = args;
    if text.get() == 0 || face.0 == 0 || script.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let look = glyphs.table.face(face).ok_or_else(|| refused(DwriteCase::NotObject))?;
    if sideways.0 != 0 {
        return Err(refused(DwriteCase::SidewaysGlyphs));
    }
    if numbers.0 != 0 && glyphs.table.digits(numbers).ok_or_else(|| refused(DwriteCase::NotObject))? != Digits::Keep {
        return Err(refused(DwriteCase::ShapedDigits));
    }
    let script = script_of(&mut glyphs, Asked { script, features, ranges })?;
    if max < length {
        glyphs.guest.write(count, &[0; 4])?;
        return Ok(Answer::new(INSUFFICIENT));
    }
    let text = units_of(&mut glyphs, text, length)?;
    let (file, number) = file_of(glyphs.files, look)?;
    let Shaped { clusters: mapped, units: described, glyphs: found, traits: kinds } = shaped(file, number, &text, rtl.0 != 0)?;
    if tag_of(script).is_none() && found.iter().zip(&kinds).any(|(glyph, kind)| *glyph != 0 && kind & 0xF != 4) {
        return Err(refused(DwriteCase::GlyphScript));
    }
    let total = u32::try_from(found.len()).map_err(|_| broken())?;
    if total > max {
        glyphs.guest.write(count, &[0; 4])?;
        return Ok(Answer::new(INSUFFICIENT));
    }
    words(&mut glyphs, clusters, &mapped)?;
    words(&mut glyphs, units, &described)?;
    words(&mut glyphs, indices, &found)?;
    words(&mut glyphs, traits, &kinds)?;
    glyphs.guest.write(count, &total.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}
