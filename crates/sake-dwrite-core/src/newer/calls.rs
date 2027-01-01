//! [`super`] の方法の一つずつ。

use super::{Answer, ComObject, Glyphs, Halt, Number, Va, designed, file_of, fixed, metrics1, panose, present, shown, broken};

/// IDWriteFont1::GetMetrics と IDWriteFontFace1::GetMetrics。
///
/// # Errors
/// 書体でも実体でもないポインタ。機械に無いか読めない書体のファイル。書けない出力先は access violation。
///
/// # 契約
/// - 後: [`metrics1`] の 48 バイトを書く。最後のエラーは変えない @test(crate::newer::tests::the_methods_answer_from_the_tables) @test(sake::guests dwnewer::the_default_host_matches_windows)
pub fn get_metrics1(mut glyphs: Glyphs<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let look = shown(&glyphs, this)?;
    let bytes = metrics1(designed(glyphs.files, look)?);
    glyphs.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDWriteFont1::GetPanose。
///
/// # Errors
/// 書体でないポインタ。機械に無いか読めない書体のファイル。書けない出力先は access violation。
///
/// # 契約
/// - 後: 書体の OS/2 の PANOSE の 10 バイトを書く @test(crate::newer::tests::the_methods_answer_from_the_tables) @test(sake::guests dwnewer::the_default_host_matches_windows)
pub fn get_panose(mut glyphs: Glyphs<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let look = shown(&glyphs, this)?;
    let bytes = panose(glyphs.files, look)?;
    glyphs.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// IDWriteFont1::IsMonospacedFont と IDWriteFontFace1::IsMonospacedFont。
///
/// # Errors
/// 書体でも実体でもないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: post の isFixedPitch が 0 でなければ TRUE @test(crate::newer::tests::the_methods_answer_from_the_tables) @test(crate::newer::tests::the_fixed_pitch_and_the_panose_agree) @test(sake::guests dwnewer::the_default_host_matches_windows)
pub fn is_monospaced(glyphs: Glyphs<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let look = shown(&glyphs, this)?;
    Ok(Answer::new(u32::from(fixed(glyphs.files, look)?)))
}

/// IDWriteFont3::HasCharacter と IDWriteFontFace3::HasCharacter (BOOL を返す)。
///
/// # Errors
/// 書体でも実体でもないポインタ。機械に無いか読めない書体のファイル。
///
/// # 契約
/// - 後: 文字のグリフが 0 でなければ TRUE @test(crate::newer::tests::the_methods_answer_from_the_tables) @test(sake::guests dwnewer::the_default_host_matches_windows)
pub fn has_character_now(glyphs: Glyphs<'_>, (this, point): (ComObject, Number)) -> Result<Answer, Halt> {
    let look = shown(&glyphs, this)?;
    let (file, face) = file_of(glyphs.files, look)?;
    Ok(Answer::new(present(file.glyph(face, point.0).ok_or_else(broken)?)))
}
