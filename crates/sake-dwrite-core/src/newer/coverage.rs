//! IDWriteFont1..3 と IDWriteFontFace1..3 の、符号位置の範囲・キャレット・縦の字形・色・手元にあるかの方法。

use sake_winapi::args::{Bool32, ComObject, DataLength, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Glyphs, broken, file_of, field, shown, SLANT};
use crate::cases::DwriteCase;
use crate::fonts::Look;
use crate::matching::OBLIQUE;

const S_OK: u32 = 0;
const E_INVALIDARG: u32 = 0x8007_0057;
const E_NOT_SUFFICIENT_BUFFER: u32 = 0x8007_007A;
/// DWRITE_LOCALITY_LOCAL。
const LOCAL: u32 = 2;

/// 引数の並び: 書体か実体、範囲の数の上限、範囲の書き出し先、範囲の数の書き出し先。
type Ranged = (ComObject, DataLength, Va, Va);

/// IDWriteFont1::GetUnicodeRanges と IDWriteFontFace1::GetUnicodeRanges。
///
/// # Errors
/// 書体でも実体でもないポインタ。機械に無いか読めない書体のファイル。書けない出力先は access violation。
///
/// # 契約
/// - 後: 範囲の書き出し先が NULL で上限が 0 でなければ、数に 0 を書いて E_INVALIDARG。他は数に全ての範囲の数を、書き出し先に上限までの (初め・終わり) を書き、上限が足りなければ E_NOT_SUFFICIENT_BUFFER、足りれば S_OK。最後のエラーは変えない @test(crate::newer::tests::ranges_answer_up_to_the_limit) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn get_unicode_ranges(mut glyphs: Glyphs<'_>, (this, DataLength(max), out, count): Ranged) -> Result<Answer, Halt> {
    let look = shown(&glyphs, this)?;
    if out.get() == 0 && max != 0 {
        glyphs.guest.write(count, &0_u32.to_le_bytes())?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    let (file, face) = file_of(glyphs.files, look)?;
    let ranges = file.unicode_ranges(face).ok_or_else(broken)?;
    let all = u32::try_from(ranges.len()).map_err(|_| broken())?;
    glyphs.guest.write(count, &all.to_le_bytes())?;
    let kept = usize::try_from(max).map_err(|_| broken())?;
    let mut bytes = Vec::new();
    for (first, last) in ranges.into_iter().take(kept) {
        bytes.extend_from_slice(&first.to_le_bytes());
        bytes.extend_from_slice(&last.to_le_bytes());
    }
    glyphs.guest.write(out, &bytes)?;
    Ok(Answer::new(if max < all { E_NOT_SUFFICIENT_BUFFER } else { S_OK }))
}

/// 書体 `look` の DWRITE_CARET_METRICS の 6 バイト。
fn caret(glyphs: &Glyphs<'_>, look: Look) -> Result<[u8; 6], Halt> {
    let (file, face) = file_of(glyphs.files, look)?;
    let mut bytes: [u8; 6] = field(file, face, *b"hhea", 18)?;
    // hhea の caretSlopeRise・caretSlopeRun・caretOffset は大きい順の並び。
    for pair in bytes.as_chunks_mut::<2>().0 {
        pair.reverse();
    }
    if look.simulations() & OBLIQUE != 0 {
        let [unit, ..] = look.row.metrics;
        let run = i32::from(unit).saturating_mul(SLANT) >> 8;
        let run = i16::try_from(run).map_err(|_| broken())?;
        let [rise_low, rise_high] = unit.to_le_bytes();
        let [run_low, run_high] = run.to_le_bytes();
        let [.., offset_low, offset_high] = bytes;
        bytes = [rise_low, rise_high, run_low, run_high, offset_low, offset_high];
    }
    Ok(bytes)
}

/// IDWriteFontFace1::GetCaretMetrics。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。書けない出力先は access violation。
///
/// # 契約
/// - 後: hhea のキャレットの傾きと位置を書く。斜体の模倣は、傾きが em と em の 87/256 (切り下げ)。最後のエラーは変えない @test(crate::newer::tests::the_caret_leans_with_the_slant) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn get_caret_metrics(mut glyphs: Glyphs<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let look = shown(&glyphs, this)?;
    let bytes = caret(&glyphs, look)?;
    glyphs.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDWriteFontFace1::HasVerticalGlyphVariants。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: GSUB に vert か vrt2 の特徴があれば TRUE @test(crate::newer::tests::colors_and_vertical_forms_come_from_the_tables) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn has_vertical_glyph_variants(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (file, face) = file_of(glyphs.files, shown(&glyphs, this)?)?;
    Ok(Answer::new(u32::from(file.vertical_variants(face).ok_or_else(broken)?)))
}

/// 書体か実体 `this` の色の表。
fn colors(glyphs: &Glyphs<'_>, this: ComObject) -> Result<sake_font::design::coverage::Colors, Halt> {
    let (file, face) = file_of(glyphs.files, shown(glyphs, this)?)?;
    file.colors(face).ok_or_else(broken)
}

/// IDWriteFont2::IsColorFont と IDWriteFontFace2::IsColorFont。
///
/// # Errors
/// 書体でも実体でもないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: COLR と CPAL の両方があれば TRUE @test(crate::newer::tests::colors_and_vertical_forms_come_from_the_tables) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn is_color_font(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(colors(&glyphs, this)?.colored)))
}

/// IDWriteFontFace2::GetColorPaletteCount。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: CPAL の配色の数。CPAL が無ければ 0 @test(crate::newer::tests::colors_and_vertical_forms_come_from_the_tables) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn get_color_palette_count(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(colors(&glyphs, this)?.palettes)))
}

/// IDWriteFontFace2::GetPaletteEntryCount。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: CPAL の配色の色の数。CPAL が無ければ 0 @test(crate::newer::tests::colors_and_vertical_forms_come_from_the_tables) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn get_palette_entry_count(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(colors(&glyphs, this)?.entries)))
}

/// IDWriteFont3::GetLocality。
///
/// # Errors
/// 書体でも実体でもないポインタ。
///
/// # 契約
/// - 後: 機械の書体は手元にある (DWRITE_LOCALITY_LOCAL) @test(crate::newer::tests::machine_fonts_are_local) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn get_locality(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    shown(&glyphs, this)?;
    Ok(Answer::new(LOCAL))
}

/// IDWriteFontFace3::IsGlyphLocal。
///
/// # Errors
/// 書体でも実体でもないポインタ。
///
/// # 契約
/// - 後: どの番号でも TRUE @test(crate::newer::tests::machine_fonts_are_local) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn is_glyph_local(glyphs: Glyphs<'_>, (this, _glyph): (ComObject, Number)) -> Result<Answer, Halt> {
    shown(&glyphs, this)?;
    Ok(Answer::new(1))
}

/// 引数の並び: 実体、番号の並び、数、取り寄せるか、答えの書き出し先。
type Asked = (ComObject, Va, DataLength, Bool32, Va);

/// 番号の並び `items` を確かめて `local` に答えを書く。並びが NULL で数が 0 でなければ FALSE を書いて E_INVALIDARG。
fn answer_local(mut glyphs: Glyphs<'_>, (this, items, count, local): (ComObject, Va, u32, Va), present: impl FnOnce(&mut Glyphs<'_>, Look) -> Result<bool, Halt>) -> Result<Answer, Halt> {
    let look = glyphs.table.face(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    if items.get() == 0 && count != 0 {
        glyphs.guest.write(local, &0_u32.to_le_bytes())?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    let answer = present(&mut glyphs, look)?;
    glyphs.guest.write(local, &u32::from(answer).to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// IDWriteFontFace3::AreCharactersLocal。
///
/// # Errors
/// 実体でないポインタ。機械に無いか読めない書体のファイル。読み書きできない並びは access violation。
///
/// # 契約
/// - 後: 並びが NULL で数が 0 でなければ FALSE を書いて E_INVALIDARG。他は、U+10FFFF までの文字が全て書体にあれば TRUE を書いて S_OK @test(crate::newer::tests::machine_fonts_are_local) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn are_characters_local(glyphs: Glyphs<'_>, (this, items, DataLength(count), _enqueue, local): Asked) -> Result<Answer, Halt> {
    answer_local(glyphs, (this, items, count, local), |glyphs, look| {
        let size = usize::try_from(count).ok().and_then(|count| count.checked_mul(4)).ok_or_else(broken)?;
        let read = glyphs.guest.read_vec(items, size)?;
        let (file, face) = file_of(glyphs.files, look)?;
        for word in read.as_chunks().0 {
            let point = u32::from_le_bytes(*word);
            if point <= 0x10_FFFF && file.glyph(face, point).ok_or_else(broken)? == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    })
}

/// IDWriteFontFace3::AreGlyphsLocal。
///
/// # Errors
/// 実体でないポインタ。書けない出力先は access violation。
///
/// # 契約
/// - 後: 並びが NULL で数が 0 でなければ FALSE を書いて E_INVALIDARG。他は TRUE を書いて S_OK @test(crate::newer::tests::machine_fonts_are_local) @test(sake::guests dwmore::the_default_host_matches_windows)
pub fn are_glyphs_local(glyphs: Glyphs<'_>, (this, items, DataLength(count), _enqueue, local): Asked) -> Result<Answer, Halt> {
    answer_local(glyphs, (this, items, count, local), |_, _| Ok(true))
}
