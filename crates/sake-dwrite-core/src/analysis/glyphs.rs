//! IDWriteTextAnalyzer::GetGlyphs と GetGlyphPlacements: 文章と書体から、グリフの並びと送り幅を作る。
//!
//! 受け手を呼ばない処理で、結果は呼び出し元の並びに書く。規則は [`rules`]、書体の読み方は [`shape`] と [`place`] にある。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::cases::DwriteCase;
use crate::faces::calls::Glyphs;
use crate::fonts::Look;

pub mod get;
pub mod place;
pub mod rules;
pub mod shape;
#[cfg(test)]
mod tests;

/// S_OK。
pub(crate) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(crate) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOT_SUFFICIENT_BUFFER (HRESULT_FROM_WIN32)。
pub(crate) const INSUFFICIENT: u32 = 0x8007_007A;

/// DWRITE_SCRIPT_ANALYSIS の用字系の番号と、その組み替えに使う ISO 15924 の 4 文字。規則を測っていない用字系は `None`。
///
/// # 契約
/// - 後: 共通・字の形の無い字・ラテン・ギリシャ・キリル・漢字・かなだけが `Some` @test(tests::only_the_measured_scripts_have_tags)
#[must_use]
pub const fn tag_of(script: u16) -> Option<[u8; 4]> {
    match script {
        0 | 1 | 49 => Some(*b"Latn"),
        22 => Some(*b"Cyrl"),
        30 => Some(*b"Grek"),
        33 => Some(*b"Hani"),
        37 | 44 => Some(*b"Kana"),
        _ => None,
    }
}

/// 呼び出し元の `DWRITE_SCRIPT_ANALYSIS` の番地と、活字の特徴の番地と範囲の数。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 用字系の分析。
    pub script: Va,
    /// 活字の特徴の並び。
    pub features: Va,
    /// 活字の特徴の範囲の数。
    pub ranges: u32,
}

/// 二つの方法の、NULL を渡せない引数と書体の実体と向き。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Opened {
    /// 文章。
    pub text: Va,
    /// 書体の実体。
    pub face: ComObject,
    /// 用字系の分析。
    pub script: Va,
    /// 横向きか。
    pub sideways: bool,
}

/// 文章か書体か用字系が NULL なら `None`。他は書体の実体の見た目。実体でないポインタと横向きは止める。
pub(crate) fn opened(glyphs: &Glyphs<'_>, Opened { text, face, script, sideways }: Opened) -> Result<Option<Look>, Halt> {
    if text.get() == 0 || face.0 == 0 || script.get() == 0 {
        return Ok(None);
    }
    let look = glyphs.table.face(face).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    if sideways {
        return Err(Halt::Refused(DwriteCase::SidewaysGlyphs.into()));
    }
    Ok(Some(look))
}
