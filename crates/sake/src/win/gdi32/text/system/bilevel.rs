//! 平滑化しない面 (8 ビットの DIB) へ描く機械のフォント: フォントの命令で升目へ合わせた輪郭を、画素の真ん中で灯す。
//!
//! 日本語の Windows (808 の PC、guest/widefont.ja-golden) の高さ 64・幅 32・太さ 100・品質 PROOF の「ＭＳ ゴシック」の画素と
//! 一つも違わない。ClearType を使う設定でも、8 ビットの DIB の画素は文字の色と背景の色の二つだけになる。

use super::{Line, Sized, SystemError, SystemFace, sized};
use crate::win::division::{ceil_div, floor_div};
use crate::win::gdi32::text::cleartype;
use crate::win::gdi32::text::font::Font;
use crate::win::gdi32::text::sysface::{FontFile, Hinted};
use crate::run::CodePage;

/// 測った大きさ (em の画素の数)。
const MEASURED: u32 = 64;
/// PROOF_QUALITY。
const PROOF: u8 = 2;

/// 論理フォント `logical` の、測った形の面と大きさ。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、太字か、下線か打ち消し線か、品質が PROOF でないか、em が 64 画素でなければ `Unmeasured`
/// - 後: 面と大きさ @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Sized, SystemError>)]
pub(in crate::win::gdi32::text) fn measured<'a>(files: &'a [FontFile], face: SystemFace, logical: &Font) -> Result<Sized<'a>, SystemError> {
    let found = sized(files, face, logical)?;
    if found.bold || logical.is_decorated() || logical.quality() != PROOF || found.size.square() != Some(MEASURED) {
        return Err(SystemError::Unmeasured);
    }
    Ok(found)
}

impl Sized<'_> {
    /// グリフ `glyph` の、命令で升目へ合わせた輪郭と標本の補い方。
    ///
    /// # 契約
    /// - 拒む: gasp が命令を使わない大きさか埋め込みのビットマップの大きさなら `Unmeasured`、[`FontFile::hinted`] の拒むものなら `Undrawable`
    /// - 後: 1/64 画素の輪郭 @test(sake::guests widefont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Result<Hinted, SystemError>)]
    fn fitted(&self, glyph: u16) -> Result<Hinted, SystemError> {
        if !self.face.draws_plain_outlines(MEASURED) {
            return Err(SystemError::Unmeasured);
        }
        self.file.hinted(self.face, glyph, self.size).ok_or(SystemError::Undrawable)
    }
}

/// 文字の列 `codes` (Unicode の符号位置) を平滑化せずに描く並び: 文字ごとの (送り幅, 灯す画素の (列, 行))。行は基線のすぐ下が 0。
///
/// # 契約
/// - 拒む: [`measured`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、輪郭を合わせるか走査できなければ `Undrawable`
/// - 後: 文字の順の送り幅と、[`cleartype::solid`] の画素 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, CodePage, &[u32]) -> Result<Line<Vec<(i64, i64)>>, SystemError>)]
pub(in crate::win::gdi32::text) fn line(files: &[FontFile], face: SystemFace, logical: &Font, code_page: CodePage, codes: &[u32]) -> Result<Line<Vec<(i64, i64)>>, SystemError> {
    let found = measured(files, face, logical)?;
    let (ascent, descent) = found.rows()?;
    let height = ascent.checked_add(descent).ok_or(SystemError::Unsized)?;
    let mut glyphs = Vec::with_capacity(codes.len());
    for &code in codes {
        let glyph = found.glyph(code)?;
        let fitted = found.fitted(glyph)?;
        let lit = cleartype::solid(&fitted.contours, fitted.dropout).ok_or(SystemError::Undrawable)?;
        glyphs.push((found.advance(glyph, code, code_page)?, lit));
    }
    Ok(Line { ascent, height, glyphs })
}

/// 1/64 画素の輪郭の左端 `least` と右端 `most` の、画素の境。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: 一番近い画素の境で、半分なら輪郭の外の側 (左端は左、右端は右) @kani(gdi_glyph_edges) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 位置はどの値でも (溢れは断る)
#[flux_rs::spec(fn(i64, i64) -> Option<(i32, i32)>)]
fn edges(least: i64, most: i64) -> Option<(i32, i32)> {
    let left = ceil_div(least.checked_sub(32)?, 64);
    let right = floor_div(most.checked_add(32)?, 64);
    Some((i32::try_from(left).ok()?, i32::try_from(right).ok()?))
}

/// 文字 `code` の ABC の幅 (前の隙間、字の幅、後ろの隙間)。
///
/// # 契約
/// - 拒む: [`line`] の拒むもの、輪郭の無い文字 (空白、測っていない) なら `MissingGlyph`
/// - 後: 命令で合わせた輪郭の両端を [`edges`] の画素の境にした幅と、送り幅との差 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, CodePage, u32) -> Result<(i32, i32, i32), SystemError>)]
pub(in crate::win::gdi32::text) fn abc(files: &[FontFile], face: SystemFace, logical: &Font, code_page: CodePage, code: u32) -> Result<(i32, i32, i32), SystemError> {
    let found = measured(files, face, logical)?;
    let glyph = found.glyph(code)?;
    let fitted = found.fitted(glyph)?;
    let columns = || fitted.contours.iter().flatten().map(|point| point.x);
    let (Some(least), Some(most)) = (columns().min(), columns().max()) else { return Err(SystemError::MissingGlyph) };
    let (left, right) = edges(least, most).ok_or(SystemError::Unsized)?;
    let apart = |to: i32, from: i32| to.checked_sub(from).ok_or(SystemError::Unsized);
    Ok((left, apart(right, left)?, apart(found.advance(glyph, code, code_page)?, right)?))
}

#[cfg(kani)]
mod proofs;
