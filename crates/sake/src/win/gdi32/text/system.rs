//! システムのフォント: 機械のフォントのファイル ([`crate::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字の合成の寸法と画素は CI の Windows (guest/textsys.golden) で測った。斜体の合成と、測っていない形の面は `SystemError` で断る。

use super::bytecode::Ppem;
use super::cleartype::{self, Image};
use super::font::Font;
use super::strike::{Dots, StrikeError};
use super::sysface::{CharRange, Face, FontFile, Panose};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::kernel32::codepage::cp932::{Encoded, encode};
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
    /// 高さが 0 か、正の高さで行の高さが em と違う面 (測っていない)、寸法が 32 ビットに収まらない。
    Unsized,
    /// 斜体の合成 (測っていない)。
    Styled,
    /// 文字が面の対応 (cmap) に無い。
    MissingGlyph,
    /// 測っていない形 (普通と太字の境の太さ・大きさに合わない幅・傾き・下線・打ち消し線・品質・PANOSE・文字の範囲・描く大きさ)。
    Unmeasured,
    /// 輪郭を読めないか、走査変換できない。
    Undrawable,
    /// Windows が面のファイルのグリフでなく、つないだ別のフォントの字を描く文字。
    Linked,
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
        files.push(FontFile::parse(font.bytes).ok_or_else(|| End::Unsupported(Unsupported::MachineFont(font.name.to_owned())))?);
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

/// システムのフォントの GetTextMetricsA の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    /// tmHeight (tmAscent + tmDescent。丸めのため em の画素の数より 1 多いことがある)。
    pub height: i32,
    /// tmAscent。
    pub ascent: i32,
    /// tmDescent。
    pub descent: i32,
    /// tmInternalLeading (tmHeight - em の画素の数)。
    pub internal: i32,
    /// tmAveCharWidth。
    pub average: i32,
    /// tmMaxCharWidth。
    pub maximum: i32,
    /// tmWeight。
    pub weight: i32,
    /// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar。
    pub chars: [u8; 4],
    /// tmPitchAndFamily。
    pub pitch_and_family: u8,
    /// tmCharSet。
    pub charset: u8,
    /// OS/2 の文字の範囲 (TEXTMETRICW の文字を [`wide_chars`] で決める)。
    pub char_range: CharRange,
}

/// FW_BOLD: 太字を合成したフォントの tmWeight。
const BOLD_WEIGHT: u16 = 700;
/// 等幅の面で、つないだ別のフォントの字になる文字 (HALFWIDTH KATAKANA MIDDLE DOT)。
const LINKED_MIDDLE_DOT: u32 = 0xFF65;
/// ANSI_CHARSET。
const ANSI_CHARSET: u8 = 0;
/// SHIFTJIS_CHARSET。
pub(super) const SHIFTJIS_CHARSET: u8 = 0x80;

/// em の単位の値 `units` を em の画素の数 `ppem` の大きさの画素にする (半分は切り上げ)。
///
/// Windows 実機 (guest/sysfont.golden): 送り幅・tmAscent・tmAveCharWidth・tmMaxCharWidth は全て
/// (値 × ppem + unitsPerEm / 2) / unitsPerEm の切り捨て。
///
/// # 契約
/// - 拒む: unitsPerEm が 0 か、32 ビットに収まらなければ `None`
/// - 後: (`units` × `ppem` + `upm` / 2) / `upm` @kani(gdi_system_scaled) @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (掛けて割るだけ、溢れは `None`)
#[flux_rs::spec(fn(u32, u32, u16) -> Option<i32>)]
pub(super) fn scaled(units: u32, ppem: u32, upm: u16) -> Option<i32> {
    let upm = u32::from(upm);
    let value = units.checked_mul(ppem)?.checked_add(upm.checked_div(2)?)?.checked_div(upm)?;
    i32::try_from(value).ok()
}

/// tmPitchAndFamily: PANOSE の (bFamilyType, bSerifStyle) と等幅か。
///
/// Windows 実機 (guest/sysfont.golden): 文字と表示 (2)・普通のゴシック (11) の面は、等幅なら FF_MODERN、
/// そうでなければ FF_SWISS に TMPF_FIXED_PITCH (可変の印) を付け、どちらも TMPF_VECTOR と TMPF_TRUETYPE を付ける。
/// 文字と表示 (2)・飾りの形の指定の無い (0) 等幅の面 (guest/fontfilew.ja-golden の kz) は FF_DONTCARE に TMPF_VECTOR と
/// TMPF_TRUETYPE。日本語版 Windows (コードページ 932、guest/outlinetm.ja-golden) では、可変の幅のゴシックの面も FF_MODERN。
///
/// # 契約
/// - 拒む: (2, 11) と等幅の (2, 0) の他は測っていないので `None`
/// - 後: (2, 11) は等幅なら 0x36、そうでなければ 932 で 0x37・1252 で 0x27。等幅の (2, 0) は 0x06 @kani(gdi_system_pitch_and_family) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は表を引くだけ
#[flux_rs::spec(fn(Panose, bool, CodePage) -> Option<u8>)]
pub(in crate::win::gdi32) const fn pitch_and_family(panose: Panose, fixed: bool, code_page: CodePage) -> Option<u8> {
    /// TMPF_FIXED_PITCH (立っていれば可変の幅)。
    const VARIABLE: u8 = 0x01;
    /// TMPF_VECTOR と TMPF_TRUETYPE。
    const OUTLINE: u8 = 0x02 | 0x04;
    /// FF_SWISS。
    const SWISS: u8 = 0x20;
    /// FF_MODERN。
    const MODERN: u8 = 0x30;
    match (panose.family, panose.serif, fixed, code_page) {
        (2, 11, true, _) => Some(MODERN | OUTLINE),
        (2, 11, false, CodePage::Japanese) => Some(MODERN | OUTLINE | VARIABLE),
        (2, 11, false, CodePage::Western) => Some(SWISS | OUTLINE | VARIABLE),
        (2, 0, true, _) => Some(OUTLINE),
        _ => None,
    }
}

/// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) から。
///
/// # 契約
/// - 拒む: usFirstCharIndex が 0 でないか usLastCharIndex が 0xFF より小さい面は測っていないので `None`
/// - 後: 0・0xFF・既定の文字・2。既定の文字は 1252 なら 1 (Windows 実機 guest/sysfont.golden)、932 なら 0xA5 (U+FF65 の
///   バイト、guest/outlinetm.ja-golden) @kani(gdi_system_chars) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, CodePage) -> Option<[u8; 4]>)]
pub(super) const fn chars(range: CharRange, code_page: CodePage) -> Option<[u8; 4]> {
    if range.first != 0 || range.last < 0xFF {
        return None;
    }
    let default = match code_page {
        CodePage::Japanese => 0xA5,
        CodePage::Western => 1,
    };
    Some([0, 0xFF, default, 2])
}

/// TEXTMETRICW の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex)・頼んだ文字集合・既定のコードページから。
///
/// Windows 実機 (guest/fontfilew.ja-golden の SHIFTJIS_CHARSET を頼んだ ＭＳ ゴシック と kz、guest/outlinetm.ja-golden の ANSI_CHARSET も頼んだ三つの面): 最初と最後は OS/2 のまま、
/// 既定の文字は 932 なら U+FF65、区切りの文字は最初が 0 なら 2、0x20 なら 0x20。コードページ 1252 の Windows で測った最初が 0 の面の既定の文字は 1。
///
/// # 契約
/// - 拒む: ANSI_CHARSET と SHIFTJIS_CHARSET の他の文字集合、最初が 0 と (932 の) 0x20 でない面は測っていないので `None`
/// - 後: (最初, 最後, 既定, 区切り) @kani(gdi_system_wide_chars) @test(sake::guests fontfilew_matches_japanese_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, u8, CodePage) -> Option<[u16; 4]>)]
pub(in crate::win::gdi32) const fn wide_chars(range: CharRange, charset: u8, code_page: CodePage) -> Option<[u16; 4]> {
    if !matches!(charset, ANSI_CHARSET | SHIFTJIS_CHARSET) {
        return None;
    }
    let (default, brk) = match (range.first, code_page) {
        (0, CodePage::Japanese) => (0xFF65, 2),
        (0x20, CodePage::Japanese) => (0xFF65, 0x20),
        (0, CodePage::Western) => (1, 2),
        _ => return None,
    };
    Some([range.first, range.last, default, brk])
}

/// 面 `face`。
///
/// # 契約
/// - 拒む: 面が無ければ `NoFace`
/// - 後: 添字の面
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace) -> Result<&Face, SystemError>)]
pub(super) fn face_of(files: &[FontFile], face: SystemFace) -> Result<&Face, SystemError> {
    files.get(face.file).and_then(|file| file.faces.get(face.face)).ok_or(SystemError::NoFace)
}

/// 論理フォントの太さ `weight` (lfWeight) は、太さ 400 の面で太字を合成するか。
///
/// Windows (guest/textsys.golden の weight): 100 から 550 は面のまま、600 から 900 は太字の合成。
///
/// # 契約
/// - 拒む: 551 から 599 は測っていないので `None`
/// - 後: 550 以下は偽、600 以上は真 @kani(gdi_system_bold) @test(sake::guests textsys::the_default_host_matches_windows)
///
/// 篩型で絞らない: 太さはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
pub(super) const fn bold(weight: u32) -> Option<bool> {
    match weight {
        0..=550 => Some(false),
        551..=599 => None,
        600.. => Some(true),
    }
}

/// 面と大きさと太字。
pub(super) struct Sized<'a> {
    /// ファイル。
    pub(super) file: &'a FontFile,
    /// 面。
    pub(super) face: &'a Face,
    /// em の画素の数。
    pub(super) size: Ppem,
    /// 太字を合成するか。
    pub(super) bold: bool,
}

/// 論理フォント `logical` の面と大きさ。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、斜体 (`Styled`)、[`bold`] の拒む太さか太さ 400 でない面の太字か、傾きか、[`across`] の拒む幅 (`Unmeasured`)、[`ppem`] の拒む高さ (`Unsized`)
/// - 後: 面と、em の画素の数と、太字を合成するか @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Sized, SystemError>)]
pub(super) fn sized<'a>(files: &'a [FontFile], at: SystemFace, logical: &Font) -> Result<Sized<'a>, SystemError> {
    let file = files.get(at.file).ok_or(SystemError::NoFace)?;
    let face = file.faces.get(at.face).ok_or(SystemError::NoFace)?;
    if logical.is_italic() {
        return Err(SystemError::Styled);
    }
    let bold = bold(logical.weight()).filter(|bold| !bold || face.weight == 400).ok_or(SystemError::Unmeasured)?;
    if logical.is_turned() {
        return Err(SystemError::Unmeasured);
    }
    let tall = ppem(logical.effective_height(), face.line_is_em()).ok_or(SystemError::Unsized)?;
    let wide = across(logical.width(), tall, face.average_width, face.upm).ok_or(SystemError::Unmeasured)?;
    Ok(Sized { file, face, size: Ppem { wide, tall }, bold })
}

/// 横の em の画素の数: 論理フォントの幅 `width` が 0 なら縦 `y` と同じ、正なら平均の幅が `width` 画素になる大きさ。
///
/// # 契約
/// - 拒む: 負の幅か、割り切れない大きさ (測っていない) か、平均の幅が正でなければ `None`
/// - 後: 平均の幅 `average` (em の単位 `upm`) が `width` 画素ちょうどになる em の画素の数 @kani(gdi_system_across) @test(sake::guests glyphbold_matches_japanese_windows)
///
/// 篩型で絞らない: 幅はどの値でも (溢れは断る)
#[flux_rs::spec(fn(i32, u32, i16, u16) -> Option<u32>)]
fn across(width: i32, y: u32, average: i16, upm: u16) -> Option<u32> {
    let (width, average) = (u32::try_from(width).ok()?, u32::from(u16::try_from(average).ok()?));
    if width == 0 {
        return Some(y);
    }
    let units = width.checked_mul(u32::from(upm))?;
    (units.checked_rem(average)? == 0).then(|| units.checked_div(average))?
}

impl Sized<'_> {
    /// 文字 `code` (Unicode の符号位置) のグリフの番号と送り幅。
    ///
    /// # 契約
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`、[`Sized::advance`] の拒むもの、輪郭をそのまま描く大きさでなく送り幅を字の命令が変える文字 ([`hinted`]) は `Unmeasured`
    /// - 後: cmap のグリフの番号と、その [`Sized::advance`] @test(the_pgothic_advances_follow_hmtx) @test(sake::guests strikes::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32, CodePage) -> Result<(u16, i32), SystemError>)]
    fn placed(&self, code: u32, code_page: CodePage) -> Result<(u16, i32), SystemError> {
        let glyph = self.glyph(code)?;
        if !self.size.square().is_some_and(|ppem| self.face.draws_plain_outlines(ppem)) && hinted(code, self.face.fixed_pitch) {
            return Err(SystemError::Unmeasured);
        }
        Ok((glyph, self.advance(glyph, code, code_page)?))
    }

    /// 文字 `code` (Unicode の符号位置) のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`
    /// - 後: cmap のグリフの番号 @test(the_pgothic_advances_follow_hmtx)
    ///
    /// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u16, SystemError>)]
    pub(super) fn glyph(&self, code: u32) -> Result<u16, SystemError> {
        glyph_of(self.face, code).ok_or(SystemError::MissingGlyph)
    }

    /// em の単位の幅 `units` の画素の数。等幅の面の、平均の幅の 2 倍の幅 (全角) は、`doubled` なら平均の幅の画素の数の 2 倍。太字の合成は 1 画素広い。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`、`doubled` で幅が変わるのに `doubled` が無ければ `Unmeasured`
    /// - 後: 等幅の面の全角で `doubled` が真なら平均の幅の [`scaled`] の 2 倍、他は [`scaled`] の値に、太字なら 1 を足したもの @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests glyphwidths::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(&Self, u32, Option<bool>) -> Result<i32, SystemError>)]
    fn widened(&self, units: u32, doubled: Option<bool>) -> Result<i32, SystemError> {
        let scaled = |units: u32| scaled(units, self.size.wide, self.face.upm);
        let average = u32::try_from(self.face.average_width).ok();
        let half = average.filter(|average| self.face.fixed_pitch && average.checked_mul(2) == Some(units));
        let plain = scaled(units).ok_or(SystemError::Unsized)?;
        let twice = match half {
            Some(average) => scaled(average).and_then(|half| half.checked_mul(2)).ok_or(SystemError::Unsized)?,
            None => plain,
        };
        let width = if twice == plain || !doubled.ok_or(SystemError::Unmeasured)? { plain } else { twice };
        width.checked_add(i32::from(self.bold)).ok_or(SystemError::Unsized)
    }

    /// 行の基線から上と下の画素の数 (tmAscent と tmDescent)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`
    /// - 後: usWinAscent と usWinDescent の [`scaled`] @test(sake::guests textsys::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 寸法はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(&Self) -> Result<(i32, i32), SystemError>)]
    fn rows(&self) -> Result<(i32, i32), SystemError> {
        let above = u32::from(self.face.win_ascent);
        let below = self.face.win_line.checked_sub(above).ok_or(SystemError::Unsized)?;
        let rows = |units: u32| scaled(units, self.size.tall, self.face.upm).ok_or(SystemError::Unsized);
        Ok((rows(above)?, rows(below)?))
    }

    /// グリフ `glyph` の送り幅 (em の単位)。
    ///
    /// # 契約
    /// - 拒む: hmtx が空なら `NoFace`
    /// - 後: hmtx の送り幅 (後ろのグリフは最後の値) @test(the_pgothic_advances_follow_hmtx)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Result<u16, SystemError>)]
    fn units(&self, glyph: u16) -> Result<u16, SystemError> {
        self.face.advances.get(usize::from(glyph)).or(self.face.advances.last()).copied().ok_or(SystemError::NoFace)
    }

    /// 文字 `code` のグリフ `glyph` の、既定の ANSI コードページ `code_page` での送り幅。
    ///
    /// # 契約
    /// - 拒む: [`Sized::units`] と [`Sized::widened`] の拒むもの
    /// - 後: hmtx の送り幅の、[`doubles`] による [`Sized::widened`] @test(the_pgothic_advances_follow_hmtx) @test(sake::guests glyphadvance::the_default_host_matches_windows) @test(sake::guests glyphdense_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16, u32, CodePage) -> Result<i32, SystemError>)]
    pub(super) fn advance(&self, glyph: u16, code: u32, code_page: CodePage) -> Result<i32, SystemError> {
        self.widened(u32::from(self.units(glyph)?), doubles(code, double_byte(code), code_page))
    }
}

/// 文字 `code` が CP932 で 2 バイトの字か。CP932 に無い字は `None`。
///
/// # 契約
/// - 拒む: CP932 に無い字なら `None`
/// - 後: [`encode`] の似た字に置き換えない答えが 2 バイトか @test(the_full_width_letters_depend_on_the_code_page)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
fn double_byte(code: u32) -> Option<bool> {
    match encode(u16::try_from(code).ok()?, false) {
        Encoded::Two(..) => Some(true),
        Encoded::One(_) => Some(false),
        Encoded::Default => None,
    }
}

/// 等幅の面の全角の字 `code` の送り幅を、半角の画素の数の 2 倍にするか。`double_byte` は CP932 で 2 バイトの字か ([`double_byte`])。
///
/// 偽なら em の単位の幅をそのまま画素にする。二つは半角の幅に端数の出る大きさでだけ違う。Windows 実機で CP932 の全ての字を測った:
/// 既定の ANSI コードページが 932 なら 2 バイトの字の全て (808、guest/glyphdense.ja-golden)、1252 ならギリシャ文字・キリル文字・ローマ数字・
/// 数学の記号・罫線と全角の空白の他 (CI の Windows、guest/glyphadvance.golden)。
///
/// # 契約
/// - 拒む: CP932 に無い字 (測っていない) なら `None`
/// - 後: 932 なら `double_byte`、1252 なら上の測った範囲の外 @kani(gdi_system_doubles) @test(the_full_width_letters_depend_on_the_code_page)
///
/// 篩型で絞らない: 符号位置はどの値でも (範囲で分けるだけ)
#[flux_rs::spec(fn(u32, Option<bool>, CodePage) -> Option<bool>)]
const fn doubles(code: u32, double_byte: Option<bool>, code_page: CodePage) -> Option<bool> {
    match (double_byte, code_page) {
        (None, _) => None,
        (Some(double_byte), CodePage::Japanese) => Some(double_byte),
        (Some(_), CodePage::Western) => Some(!matches!(code, 0..=0x0451 | 0x2160..=0x2312 | 0x2500..=0x254B | 0x3000)),
    }
}

/// A 版の関数の文字の引数 `ch` の符号位置: 0xFF までは 1 バイトの字、大きければ上の位が先のバイトの 2 バイトの字。
///
/// # 契約
/// - 拒む: 0xFFFF を超える値か、コードページの一つの字でなければ `None`
/// - 後: 既定の ANSI コードページ `code_page` で読んだ UTF-16 の一つの単位 @test(sake::guests glyphbold_matches_japanese_windows)
///
/// 篩型で絞らない: 値はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, CodePage) -> Option<u32>)]
pub(super) fn code_of(ch: u32, code_page: CodePage) -> Option<u32> {
    let [lead, trail] = u16::try_from(ch).ok()?.to_be_bytes();
    let bytes: &[u8] = if lead == 0 { &[trail] } else { &[lead, trail] };
    match wide(bytes, code_page)?.as_slice() {
        [unit] => Some(u32::from(*unit)),
        _ => None,
    }
}

/// 文字 `code` (Unicode の符号位置) の、既定の ANSI コードページ `code_page` での送り幅 (画素)。
///
/// # 契約
/// - 拒む: [`sized`] と [`Sized::placed`] の拒むもの
/// - 後: hmtx の送り幅を [`scaled`] で大きさにした値 (Windows 実機 guest/sysfont.golden の widths・letters、guest/strikes.golden)。太字の合成は 1 広い @test(sake::guests sysfont::the_default_host_matches_windows) @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u32, CodePage) -> Result<i32, SystemError>)]
pub(super) fn advance(files: &[FontFile], face: SystemFace, logical: &Font, code: u32, code_page: CodePage) -> Result<i32, SystemError> {
    sized(files, face, logical)?.placed(code, code_page).map(|(_, width)| width)
}

/// 送り幅が hmtx を大きさに比べた値にならないことがある文字か。
///
/// Windows 実機 (CI の windows-2025、msgothic.ttc の 10 から 22 画素): 可変の幅の面では、半角のカナのいくつかが 1 画素広い。等幅の面の
/// 全角の字の送り幅は [`doubles`] が決める。
///
/// # 契約
/// - 後: 可変の幅の面の半角のカナ (U+FF61 から U+FF9F) なら真 @kani(gdi_system_hinted) @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool) -> bool)]
pub(super) const fn hinted(code: u32, fixed: bool) -> bool {
    !fixed && code >= 0xFF61 && code <= 0xFF9F
}

/// 埋め込みビットマップで一行を並べられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineError {
    /// 面の寸法を引けない。
    System(SystemError),
    /// 像を引けない。
    Strike(StrikeError),
}

/// 埋め込みビットマップで並べた一行の文字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrikeLine {
    /// 行の幅 (送り幅の和)。
    pub width: i32,
    /// 行の高さ (tmHeight)。
    pub height: i32,
    /// 行の上端から基準の線まで (tmAscent)。
    pub ascent: i32,
    /// 文字ごとの (行の左端からのペンの位置, 像)。
    pub glyphs: Vec<(i32, Dots)>,
}

/// 文字の並び `codes` (Unicode の符号位置) を、面の埋め込みビットマップで一行に並べる。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、太字か下線か打ち消し線か、横と縦の違う大きさなら `Unmeasured`、その大きさの像か文字の像を引けなければ `Strike`、32 ビットに収まらなければ `Unsized`
/// - 後: ペンは文字ごとに [`Sized::placed`] の送り幅だけ進み、tmAscent と tmHeight は [`Sized::rows`] (Windows 実機 guest/strikes.golden) @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, CodePage, &[u32]) -> Result<StrikeLine, LineError>)]
pub(super) fn strike_line(files: &[FontFile], face: SystemFace, logical: &Font, code_page: CodePage, codes: &[u32]) -> Result<StrikeLine, LineError> {
    let found = sized(files, face, logical).map_err(LineError::System)?;
    if found.bold || logical.is_decorated() {
        return Err(LineError::System(SystemError::Unmeasured));
    }
    let ppem = found.size.square().ok_or(LineError::System(SystemError::Unmeasured))?;
    let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index)).filter(|strikes| strikes.has(ppem)).ok_or(LineError::Strike(StrikeError::NoStrike))?;
    let mut width = 0i32;
    let mut glyphs = Vec::with_capacity(codes.len());
    for &code in codes {
        let (glyph, step) = found.placed(code, code_page).map_err(LineError::System)?;
        glyphs.push((width, strikes.dots(ppem, glyph).map_err(LineError::Strike)?));
        width = width.checked_add(step).ok_or(LineError::System(SystemError::Unsized))?;
    }
    let (ascent, descent) = found.rows().map_err(LineError::System)?;
    let height = ascent.checked_add(descent).ok_or(LineError::System(SystemError::Unsized))?;
    Ok(StrikeLine { width, height, ascent, glyphs })
}

/// 面 `face` の文字 `code` のグリフの番号 (対応の並びは符号位置の順なので、半分ずつ狭めて探す)。
///
/// # 契約
/// - 拒む: 文字が面の対応に無ければ `None`
/// - 後: 対応の並びのその文字のグリフ @test(the_binary_search_finds_what_a_scan_finds)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Face, u32) -> Option<u16>)]
fn glyph_of(face: &Face, code: u32) -> Option<u16> {
    let at = face.cmap.partition_point(|(have, _)| *have < code);
    face.cmap.get(at).filter(|(have, _)| *have == code).map(|(_, glyph)| *glyph)
}

/// 描く大きさの上限 (em の画素の数): 太字の合成と、そうでない面のまま。
const LARGEST_BOLD: u32 = 100;
const LARGEST: u32 = 200;
/// ClearType で描く品質 (DEFAULT・DRAFT・PROOF・CLEARTYPE・CLEARTYPE_NATURAL)。
const CLEARTYPE_QUALITIES: [u8; 5] = [0, 1, 2, 5, 6];

/// 文字の列 `codes` (Unicode の符号位置) を描く並び: tmAscent・行の高さと、文字ごとの (送り幅, 濃さの像)。
///
/// # 契約
/// - 拒む: [`sized`]・[`metrics`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、ClearType でない品質か、命令か埋め込みのビットマップを使う大きさか、横と縦の違う大きさか、測った上限を超える大きさなら `Unmeasured`、輪郭を描けなければ `Undrawable`
/// - 後: 文字の順の送り幅と [`cleartype::image`] の像。像は基線から上 tmAscent・下 tmDescent の行だけを描く @test(sake::guests textsys::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, CodePage, &[u32]) -> Result<Line<Image>, SystemError>)]
pub(super) fn line(files: &[FontFile], face: SystemFace, logical: &Font, code_page: CodePage, codes: &[u32]) -> Result<Line<Image>, SystemError> {
    let metrics = metrics(files, face, logical, logical.charset(), code_page)?;
    let found = sized(files, face, logical)?;
    let ppem = found.size.square().ok_or(SystemError::Unmeasured)?;
    let largest = if found.bold { LARGEST_BOLD } else { LARGEST };
    if !CLEARTYPE_QUALITIES.contains(&logical.quality()) || !found.face.draws_plain_outlines(ppem) || ppem > largest {
        return Err(SystemError::Unmeasured);
    }
    let mut glyphs = Vec::with_capacity(codes.len());
    for &code in codes {
        let (glyph, step) = found.placed(code, code_page)?;
        let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
        let image = cleartype::image(&contours, found.face, ppem, found.bold).ok_or(SystemError::Undrawable)?;
        glyphs.push((step, image));
    }
    Ok(Line { ascent: metrics.ascent, height: metrics.height, glyphs })
}

/// 描く文字の並び ([`line`] の濃さの像か、[`bilevel::line`] の画素)。
pub(super) struct Line<Shape> {
    /// tmAscent。
    pub(super) ascent: i32,
    /// tmHeight。
    pub(super) height: i32,
    /// 文字ごとの (送り幅, 形)。
    pub(super) glyphs: Vec<(i32, Shape)>,
}

/// tmHeight (ダイアログの基準の単位の高さ)。
///
/// # 契約
/// - 拒む: [`sized`]・[`Sized::rows`] の拒むもの、32 ビットに収まらなければ `Unsized`
/// - 後: 行の上と下の画素の数の和 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<i32, SystemError>)]
pub(super) fn height(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<i32, SystemError> {
    let (ascent, descent) = sized(files, face, logical)?.rows()?;
    ascent.checked_add(descent).ok_or(SystemError::Unsized)
}

/// 文字 `code` の形を、Windows が面 `face` のファイルのグリフから描くか。
///
/// Windows 実機 (808、guest/glyphsweep.h の測り): 等幅の面の半角の中点 (U+FF65) だけは、面のグリフ (四角) でなく丸い点を描く。
///
/// # 契約
/// - 後: 等幅の面の U+FF65 なら偽 @test(the_linked_middle_dot_is_refused)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Face, u32) -> bool)]
pub(super) const fn draws_own_glyph(face: &Face, code: u32) -> bool {
    !(face.fixed_pitch && code == LINKED_MIDDLE_DOT)
}

/// GetTextMetricsA の寸法。
///
/// Windows 実機 (guest/sysfont.golden): tmAscent は usWinAscent、tmDescent は usWinDescent を [`scaled`] で、
/// tmHeight はその和 (MS ゴシックの 32 と 96 画素では 1 多い)、tmInternalLeading は em との差、行間は 0、tmAveCharWidth は xAvgCharWidth、tmMaxCharWidth は head の xMax - xMin を [`scaled`] で。
/// 太字の合成 (guest/textsys.golden の metrics) は二つの幅が 1 広く、tmWeight は 700。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、下線か打ち消し線か、ANSI_CHARSET と SHIFTJIS_CHARSET の他の文字集合か、PANOSE か文字の範囲が測っていない形なら
///   `Unmeasured`、32 ビットに収まらなければ `Unsized`
/// - 後: 上の寸法と、tmCharSet は `charset` @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u8, CodePage) -> Result<Metrics, SystemError>)]
pub(super) fn metrics(files: &[FontFile], face: SystemFace, logical: &Font, charset: u8, code_page: CodePage) -> Result<Metrics, SystemError> {
    let sized = sized(files, face, logical)?;
    let found = sized.face;
    if logical.is_decorated() || !matches!(charset, ANSI_CHARSET | SHIFTJIS_CHARSET) {
        return Err(SystemError::Unmeasured);
    }
    let units = |value: i32| u32::try_from(value).map_err(|_| SystemError::Unmeasured);
    let ppem = i32::try_from(sized.size.tall).map_err(|_| SystemError::Unsized)?;
    let (ascent, descent) = sized.rows()?;
    let height = ascent.checked_add(descent).ok_or(SystemError::Unsized)?;
    let average = sized.widened(units(i32::from(found.average_width))?, None)?;
    let maximum = sized.widened(units(found.box_width)?, None)?;
    Ok(Metrics {
        height,
        ascent,
        descent,
        internal: height.checked_sub(ppem).ok_or(SystemError::Unsized)?,
        average,
        maximum,
        weight: i32::from(if sized.bold { BOLD_WEIGHT } else { found.weight }),
        chars: chars(found.char_range, code_page).ok_or(SystemError::Unmeasured)?,
        pitch_and_family: pitch_and_family(found.panose, found.fixed_pitch, code_page).ok_or(SystemError::Unmeasured)?,
        charset,
        char_range: found.char_range,
    })
}

/// 名前 `name` (既定の ANSI コードページ `code_page` のバイト、最初の NUL まで) が面の名前 1 の綴り (全ての言語) のどれかと
/// 大文字と小文字まで同じか (GetTextFaceA が選んだ名前をそのまま返す場合)。
///
/// Windows 実機: 英語の名前で選んだ面は英語の名前 (guest/sysfont.golden の face)、日本語の名前で選んだ面は日本語の名前の
/// 932 のバイト (guest/fontw.ja-golden の trial の textface) を返す。
///
/// # 契約
/// - 拒む: 面が無ければ `NoFace`
/// - 後: コードページで読めて、面の綴りのどれかと単位まで同じなら `true`、他は `false` @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontw_matches_japanese_windows)
///
/// 篩型で絞らない: 添字や名前はどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &[u8], CodePage) -> Result<bool, SystemError>)]
pub(super) fn spelled(files: &[FontFile], face: SystemFace, name: &[u8], code_page: CodePage) -> Result<bool, SystemError> {
    let found = face_of(files, face)?;
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    Ok(wide(name, code_page).is_some_and(|units| found.names.contains(&units)))
}

pub(super) mod bilevel;

#[cfg(test)]
pub(super) mod tests;

#[cfg(kani)]
mod proofs;
