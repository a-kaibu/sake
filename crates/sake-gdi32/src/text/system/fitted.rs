//! ClearType の命令の実行で Windows の画素になると測った字。
//!
//! CI の Windows の Microsoft Sans Serif の画素 (guest/shellglyphs.golden) と合う書体・大きさ・品質・字だけを答え、他は測っていない。

use sake::run::CodePage;

use super::{Face, FontFile, SystemError, SystemFace, glyph_of, sized};
use crate::text::font::Font;

/// 測った書体の英語の名前。
const FACE: &str = "Microsoft Sans Serif";
/// 測った em の画素の数。
const SIZES: [u32; 8] = [11, 12, 13, 14, 15, 16, 18, 19];
/// 測った品質 (DEFAULT・DRAFT・PROOF・CLEARTYPE)。
const QUALITIES: [u8; 4] = [0, 1, 2, 5];
/// ASCII の字の符号位置。
const ASCII: std::ops::RangeInclusive<u32> = 0x20..=0x7E;

/// 大きさ `ppem` で、実行した画素が Windows と合わない 1252 の 0x80 以上の字の符号位置 (送り幅は合う)。
const fn unpainted(ppem: u32) -> &'static [u32] {
    match ppem {
        11 | 14 => &[0xA5],
        12 => &[0x192, 0xA5, 0xD8],
        13 => &[0xA5, 0xD8],
        15 => &[0xA5, 0xF8],
        16 => &[0xA5, 0xBE, 0xE7],
        18 => &[0x192, 0xA5],
        _ => &[0x192, 0x2C6, 0x2122, 0xA5],
    }
}

/// 面 `face` の太字でない大きさ `ppem` で、1252 の 0x80 以上のバイト `byte` の文字の符号位置。送り幅を測っていなければ `None`。
///
/// # 契約
/// - 後: [`FACE`] の太字でない [`SIZES`] の大きさで、面に字のあるバイトならその符号位置 @test(sake::guests shellwest::the_default_host_matches_windows) @test(sake::guests shellmid::the_default_host_matches_windows)
pub(super) fn western_code(face: &Face, ppem: u32, bold: bool, byte: u8) -> Option<u32> {
    if bold || !SIZES.contains(&ppem) || !is_face(face) {
        return None;
    }
    let code = u32::from(*sake_kernel32_core::codepage::wide(&[byte], CodePage::Western)?.first()?);
    glyph_of(face, code).map(|_| code)
}

fn is_face(face: &Face) -> bool {
    face.english.iter().copied().eq(FACE.encode_utf16())
}

/// 描く字の書体・大きさ・品質・グリフ。
pub(super) struct Drawn<'a> {
    pub(super) face: &'a Face,
    pub(super) ppem: u32,
    pub(super) quality: u8,
    pub(super) bold: bool,
    pub(super) glyph: u16,
}

/// その字を ClearType の命令の実行で描くと Windows の画素になると測ったか。
///
/// # 契約
/// - 後: [`FACE`] の太字でない [`SIZES`] の大きさの [`QUALITIES`] の品質で、[`ASCII`] の字か、[`unpainted`] でない 1252 の 0x80 以上の字のグリフなら真 @test(sake::guests shellglyphs::the_default_host_matches_windows) @test(sake::guests shellwest::the_default_host_matches_windows) @test(sake::guests shellqualities::the_default_host_matches_windows)
pub(super) fn is_measured(Drawn { face, ppem, quality, bold, glyph }: &Drawn<'_>) -> bool {
    let drawn = |byte: u8| western_code(face, *ppem, *bold, byte).filter(|code| !unpainted(*ppem).contains(code));
    !bold
        && SIZES.contains(ppem)
        && QUALITIES.contains(quality)
        && is_face(face)
        && ASCII.clone().chain((0x80..=u8::MAX).filter_map(drawn)).any(|code| glyph_of(face, code) == Some(*glyph))
}

/// 論理フォント `logical` で、1252 の 0x80 以上のバイト `byte` の文字の符号位置。測っていなければ `None`。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの
/// - 後: 1252 の面の [`western_code`]、他は `None` @test(sake::guests shellwest::the_default_host_matches_windows)
pub(in crate::text) fn byte_code(files: &[FontFile], face: SystemFace, logical: &Font, byte: u8) -> Result<Option<u32>, SystemError> {
    if face.code_page != CodePage::Western {
        return Ok(None);
    }
    let found = sized(files, face, logical)?;
    Ok(found.size.square().and_then(|ppem| western_code(found.face, ppem, found.bold, byte)))
}
