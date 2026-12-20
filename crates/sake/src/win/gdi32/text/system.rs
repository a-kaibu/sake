//! システムのフォント: 機械のフォントのファイル ([`crate::run::MachineFont`]) の面を名前で選び、埋め込みビットマップの
//! 大きさで寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 埋め込みビットマップの無い大きさと、太字・斜体の合成は測っていないので `SystemError` で断る。

use super::font::Font;
use super::sysface::{FontFile, GlyphMetrics};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::ctype::upper;

/// 機械のフォントの面 (Gdi の system のファイルの添字と、その中の面の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemFace {
    /// ファイルの添字。
    pub file: usize,
    /// ファイルの中の面の添字。
    pub face: usize,
}

/// システムのフォントの寸法を引けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemError {
    /// 面かファイルが無い (Gdi の表の誤り)。
    NoFace,
    /// 高さが 0 か、その大きさの埋め込みビットマップが無い (輪郭から寸法を作る大きさは測っていない)。
    NoStrike,
    /// 太字か斜体の合成 (測っていない)。
    Styled,
    /// 文字が面の対応 (cmap) に無いか、その大きさの埋め込みビットマップに無い。
    MissingGlyph,
}

/// 機械のフォントのファイルを読む。
///
/// # 契約
/// - 拒む: 読めないファイルがあれば `Unsupported::MachineFont` (ファイルの名前)
/// - 後: 与えた順のファイルの面 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[MachineFont]) -> Result<Vec<FontFile>, End>)]
pub(in crate::win) fn load(fonts: &[MachineFont<'_>]) -> Result<Vec<FontFile>, End> {
    let mut files = Vec::new();
    for font in fonts {
        files.push(FontFile::parse(font.bytes.to_vec()).ok_or_else(|| End::Unsupported(Unsupported::MachineFont(font.name.to_owned())))?);
    }
    Ok(files)
}

/// 名前 `face` (既定の ANSI コードページ `code_page` のバイト、最初の NUL まで) の機械のフォントの面。
///
/// # 契約
/// - 拒む: 空の名前、コードページで読めない名前、どの面の名前 1 の綴り (全ての言語) とも LCMAP_UPPERCASE の写しで一致しなければ `None`
/// - 後: ファイルの順・面の順で最初に一致する面 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[FontFile], &[u8], CodePage) -> Option<SystemFace>)]
pub(super) fn find(files: &[FontFile], face: &[u8], code_page: CodePage) -> Option<SystemFace> {
    let name = face.split(|&byte| byte == 0).next().unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    let want: Vec<u16> = wide(name, code_page)?.into_iter().map(upper).collect();
    for (file, font) in files.iter().enumerate() {
        for (index, candidate) in font.faces.iter().enumerate() {
            if candidate.names.iter().any(|spelled| spelled.len() == want.len() && spelled.iter().zip(&want).all(|(have, want)| upper(*have) == *want)) {
                return Some(SystemFace { file, face: index });
            }
        }
    }
    None
}

/// 論理フォントの高さ `height` (lfHeight) の em の画素の数。
///
/// # 契約
/// - 拒む: 0 か、正の高さで行の高さ (usWinAscent + usWinDescent) が em の単位と違う面なら `None`
/// - 後: 負の高さはその大きさ、正の高さ (行の高さ) は行の高さ = em の面ではその大きさ @kani(gdi_system_ppem)
///
/// 篩型で絞らない: 高さはどの値でも (符号で分けるだけ)
#[flux_rs::spec(fn(i32, bool) -> Option<u32>)]
pub(super) const fn ppem(height: i32, line_is_em: bool) -> Option<u32> {
    if height < 0 {
        Some(height.unsigned_abs())
    } else if height > 0 && line_is_em {
        Some(height.cast_unsigned())
    } else {
        None
    }
}

/// 面と大きさ: 論理フォント `logical` の面の埋め込みビットマップの大きさの添字。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、太字か斜体 (`Styled`)、[`ppem`] の拒む高さかその大きさの埋め込みビットマップが無い (`NoStrike`)
/// - 後: (ファイル, 面の添字, 大きさの添字) @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<(&FontFile, usize, usize), SystemError>)]
fn strike<'a>(files: &'a [FontFile], face: SystemFace, logical: &Font) -> Result<(&'a FontFile, usize, usize), SystemError> {
    let file = files.get(face.file).ok_or(SystemError::NoFace)?;
    let found = file.faces.get(face.face).ok_or(SystemError::NoFace)?;
    if logical.is_bold() || logical.is_italic() {
        return Err(SystemError::Styled);
    }
    let size = ppem(logical.effective_height(), found.line_is_em()).ok_or(SystemError::NoStrike)?;
    let index = found.strikes.iter().position(|strike| u32::from(strike.ppem) == size).ok_or(SystemError::NoStrike)?;
    Ok((file, face.face, index))
}

/// 文字 `code` (Unicode の符号位置) のグリフの寸法。
///
/// # 契約
/// - 拒む: [`strike`] の拒むもの、文字が面の対応に無いか埋め込みビットマップに無ければ `MissingGlyph`
/// - 後: その大きさの埋め込みビットマップのグリフの寸法 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u32) -> Result<GlyphMetrics, SystemError>)]
pub(super) fn glyph_metrics(files: &[FontFile], face: SystemFace, logical: &Font, code: u32) -> Result<GlyphMetrics, SystemError> {
    let (file, index, size) = strike(files, face, logical)?;
    let glyph = file.faces.get(index).ok_or(SystemError::NoFace)?.cmap.iter().find(|(cp, _)| *cp == code).ok_or(SystemError::MissingGlyph)?.1;
    Ok(file.bitmap(index, size, glyph).ok_or(SystemError::MissingGlyph)?.metrics)
}

/// 行の寸法: (tmHeight, tmAscent, tmDescent)。
///
/// # 契約
/// - 拒む: [`strike`] の拒むもの
/// - 後: 埋め込みビットマップの大きさの横書きの行の上の高さと下の深さ、その和の高さ @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<(i32, i32, i32), SystemError>)]
pub(super) fn line(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<(i32, i32, i32), SystemError> {
    let (file, index, size) = strike(files, face, logical)?;
    let found = file.faces.get(index).and_then(|face| face.strikes.get(size)).ok_or(SystemError::NoFace)?;
    let (ascent, descent) = (i32::from(found.ascender), i32::from(found.descender).saturating_neg());
    Ok((ascent.saturating_add(descent), ascent, descent))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
