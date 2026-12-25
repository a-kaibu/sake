//! 日本語の文字の幅を測った ＭＳ Ｐゴシック の大きさ。

use super::{FontFile, Font, SHIFTJIS_CHARSET, Sized, SystemError, SystemFace, charset, sized};

/// ＭＳ Ｐゴシック の CP932 の文字の送り幅を測った大きさと太さか。
///
/// # 契約
/// - 後: 大きさ 11 の普通の太さと、大きさ 12・16 の普通の太さか合成の太字なら真 @kani(gdi_system_japanese_sizes) @test(sake::wizard wiztext_matches_japanese_windows) @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool) -> bool)]
pub(super) const fn is_japanese_size(ppem: u32, bold: bool) -> bool {
    match ppem {
        11 => !bold,
        12 | 16 => true,
        _ => false,
    }
}

/// 日本語の文字の幅を測った ＭＳ Ｐゴシック の面と大きさ。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、ＭＳ Ｐゴシック でないか [`is_japanese_size`] でない大きさか、[`charset`] が SHIFTJIS_CHARSET でなければ `Unmeasured`
/// - 後: [`sized`] の面と大きさ @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: 論理フォントはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Sized, SystemError>)]
fn japanese_sized<'a>(files: &'a [FontFile], face: SystemFace, logical: &Font) -> Result<Sized<'a>, SystemError> {
    let found = sized(files, face, logical)?;
    let named = found.face.english.iter().copied().eq("MS PGothic".encode_utf16());
    if !named || !found.size.square().is_some_and(|ppem| is_japanese_size(ppem, found.bold)) || charset(logical.charset(), face.code_page) != Some(SHIFTJIS_CHARSET) {
        return Err(SystemError::Unmeasured);
    }
    Ok(found)
}

/// 日本語の文字の幅を測った ＭＳ Ｐゴシック の、em の画素の数と合成の太字。
///
/// # 契約
/// - 拒む: [`japanese_sized`] の拒むもの
/// - 後: 大きさと太字 @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: 論理フォントはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<(u32, bool), SystemError>)]
pub(in crate::win::gdi32::text) fn japanese_scale(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<(u32, bool), SystemError> {
    let found = japanese_sized(files, face, logical)?;
    Ok((found.size.square().ok_or(SystemError::Unmeasured)?, found.bold))
}
