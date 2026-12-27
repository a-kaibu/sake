//! ClearType の命令の実行で Windows の画素になると測った字。
//!
//! CI の Windows の Microsoft Sans Serif の画素 (guest/shellglyphs.golden) と合う書体・大きさ・品質・字だけを答え、他は測っていない。

use super::{Face, glyph_of};

/// 測った書体の英語の名前。
const FACE: &str = "Microsoft Sans Serif";
/// 測った em の画素の数。
const SIZES: [u32; 4] = [11, 13, 16, 19];
/// 測った品質 (DEFAULT・DRAFT・PROOF・CLEARTYPE)。
const QUALITIES: [u8; 4] = [0, 1, 2, 5];
/// 測った字の符号位置。
const CODES: std::ops::RangeInclusive<u32> = 0x20..=0x7E;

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
/// - 後: [`FACE`] の太字でない [`SIZES`] の大きさの [`QUALITIES`] の品質で、[`CODES`] の字のグリフなら真 @test(sake::guests shellglyphs::the_default_host_matches_windows)
pub(super) fn is_measured(Drawn { face, ppem, quality, bold, glyph }: &Drawn<'_>) -> bool {
    !bold && SIZES.contains(ppem) && QUALITIES.contains(quality) && face.english.iter().copied().eq(FACE.encode_utf16()) && CODES.clone().any(|code| glyph_of(face, code) == Some(*glyph))
}
