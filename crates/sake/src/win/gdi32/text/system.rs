//! システムのフォント: 機械のフォントのファイル ([`crate::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字の合成の寸法と画素は CI の Windows (guest/textsys.golden) で測った。斜体の合成と、測っていない形の面は `SystemError` で断る。

use super::cleartype::{self, Image};
use super::font::Font;
use super::strike::Bitmap;
use super::sysface::{CharRange, Face, FontFile, Panose};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::kernel32::ctype::upper;

/// 機械のフォントの面 (Gdi の system のファイルの添字と、その中の面の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemFace {
    /// ファイルの添字。
    pub file: usize,
    /// ファイルの中の面の添字。
    pub face: usize,
    /// 面を選んだ機械の既定の ANSI コードページ (文字集合と TEXTMETRIC の文字と形を決める)。
    pub code_page: CodePage,
    /// 面を選んだ訳。
    pub choice: Choice,
}

/// 機械のフォントの面を選んだ訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 頼んだ名前が面の名前。
    Named,
    /// 頼んだ名前がレジストリの FontSubstitutes の別名。
    Substituted,
    /// 頼んだ名前の面が無く、文字集合で選んだ。
    Mapped,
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

/// 日本語版の機械のレジストリの FontSubstitutes: 別名 (大文字) と、それが指す面の名前 (大文字)。
///
/// MS Shell Dlg は日本語版 Windows 実機の値 (guest/fontsubst.ja-golden)。MS Shell Dlg 2 は、実機の値の Tahoma が sake の機械のフォントに
/// 無いので、実機が Tahoma に無い日本語の字を引く先 (FontLink の SystemLink の初め) の MS UI Gothic を指す。
const SUBSTITUTES_JAPANESE: [(&str, &str); 2] = [("MS SHELL DLG", "MS UI GOTHIC"), ("MS SHELL DLG 2", "MS UI GOTHIC")];
/// 日本語版 Windows が、無い名前の、日本語の文字集合を頼んだ論理フォントに選ぶ面 (大文字。guest/fontsubst.ja-golden の SakeMissing)。
const MAPPED_JAPANESE: &str = "MS PGOTHIC";

/// 大文字の UTF-16 の名前 `want` と名前 1 の綴り (全ての言語) のどれかが LCMAP_UPPERCASE の写しで一致する、最初の面の添字 (ファイルと面)。
///
/// # 契約
/// - 拒む: 一致する面が無ければ `None`
/// - 後: ファイルの順・面の順で最初に一致する面 @test(faces_are_found_by_every_spelling_of_their_name)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[FontFile], &[u16]) -> Option<(usize, usize)>)]
fn named(files: &[FontFile], want: &[u16]) -> Option<(usize, usize)> {
    for (file, font) in files.iter().enumerate() {
        for (index, candidate) in font.faces.iter().enumerate() {
            if candidate.names.iter().any(|spelled| spelled.len() == want.len() && spelled.iter().zip(want).all(|(have, want)| upper(*have) == *want)) {
                return Some((file, index));
            }
        }
    }
    None
}

/// 名前 `face` (既定の ANSI コードページ `code_page` のバイト、最初の NUL まで) と頼んだ文字集合 `asked` の機械のフォントの面。
///
/// # 契約
/// - 拒む: 空の名前、コードページで読めない名前、どの面とも一致しない名前 ([`SUBSTITUTES_JAPANESE`] の別名と、932 で [`charset`] が SHIFTJIS_CHARSET の名前を除く) なら `None`
/// - 後: 一致すれば [`named`] の面、932 の別名は指す面、932 で日本語の文字集合を頼んだ無い名前は [`MAPPED_JAPANESE`] の面 @test(faces_are_found_by_every_spelling_of_their_name) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[FontFile], &[u8], u8, CodePage) -> Option<SystemFace>)]
pub(super) fn find(files: &[FontFile], face: &[u8], asked: u8, code_page: CodePage) -> Option<SystemFace> {
    let name = face.split(|&byte| byte == 0).next().unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    let want: Vec<u16> = wide(name, code_page)?.into_iter().map(upper).collect();
    let of = |(file, face): (usize, usize), choice| SystemFace { file, face, code_page, choice };
    let target = |name: &str| named(files, &name.encode_utf16().collect::<Vec<u16>>());
    match code_page {
        CodePage::Western => named(files, &want).map(|at| of(at, Choice::Named)),
        CodePage::Japanese => {
            if let Some((_, to)) = SUBSTITUTES_JAPANESE.iter().find(|(alias, _)| want.iter().copied().eq(alias.encode_utf16())) {
                return target(to).map(|at| of(at, Choice::Substituted));
            }
            if let Some(at) = named(files, &want) {
                return Some(of(at, Choice::Named));
            }
            if charset(asked, code_page) != Some(SHIFTJIS_CHARSET) {
                return None;
            }
            target(MAPPED_JAPANESE).map(|at| of(at, Choice::Mapped))
        }
    }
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
    /// tmCharSet ([`charset`])。
    pub charset: u8,
    /// OS/2 の文字の範囲 (TEXTMETRICW の文字を [`wide_chars`] で決める)。
    pub char_range: CharRange,
}

/// FW_BOLD: 太字を合成したフォントの tmWeight。
const BOLD_WEIGHT: u16 = 700;
/// ANSI_CHARSET。
const ANSI_CHARSET: u8 = 0;
/// DEFAULT_CHARSET。
const DEFAULT_CHARSET: u8 = 1;
/// SHIFTJIS_CHARSET。
pub(super) const SHIFTJIS_CHARSET: u8 = 0x80;

/// ダイアログのテンプレートの書体のフォントの lfCharSet: テンプレートの文字集合ではなく、既定の ANSI コードページ `code_page` で決まる。
///
/// # 契約
/// - 後: 932 は SHIFTJIS_CHARSET、1252 は ANSI_CHARSET @kani(gdi_dialog_charset) @test(sake::guests fontsubst_matches_japanese_windows) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: コードページは二つだけ (分けるだけ)
#[flux_rs::spec(fn(CodePage) -> u8)]
pub(super) const fn dialog_charset(code_page: CodePage) -> u8 {
    match code_page {
        CodePage::Japanese => SHIFTJIS_CHARSET,
        CodePage::Western => ANSI_CHARSET,
    }
}

/// 機械のフォントに結んだ論理フォントの文字集合 (tmCharSet、文字列の読み方): 頼んだ lfCharSet `asked`。DEFAULT_CHARSET は既定の
/// ANSI コードページ `code_page` の文字集合。
///
/// # 契約
/// - 拒む: ANSI_CHARSET・SHIFTJIS_CHARSET・932 の DEFAULT_CHARSET の他は測っていないので `None`
/// - 後: ANSI_CHARSET と SHIFTJIS_CHARSET はそのまま、932 の DEFAULT_CHARSET は SHIFTJIS_CHARSET @kani(gdi_system_charset) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(u8, CodePage) -> Option<u8>)]
pub(super) const fn charset(asked: u8, code_page: CodePage) -> Option<u8> {
    match (asked, code_page) {
        (ANSI_CHARSET | SHIFTJIS_CHARSET, CodePage::Japanese | CodePage::Western) => Some(asked),
        (DEFAULT_CHARSET, CodePage::Japanese) => Some(SHIFTJIS_CHARSET),
        _ => None,
    }
}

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
/// TMPF_TRUETYPE。
///
/// # 契約
/// - 拒む: (2, 11) と等幅の (2, 0) の他は測っていないので `None`
/// - 後: (2, 11) は等幅なら 0x36、そうでなければ 0x27。等幅の (2, 0) は 0x06 @kani(gdi_system_pitch_and_family) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は表を引くだけ
#[flux_rs::spec(fn(Panose, bool) -> Option<u8>)]
pub(in crate::win::gdi32) const fn pitch_and_family(panose: Panose, fixed: bool) -> Option<u8> {
    /// TMPF_FIXED_PITCH (立っていれば可変の幅)。
    const VARIABLE: u8 = 0x01;
    /// TMPF_VECTOR と TMPF_TRUETYPE。
    const OUTLINE: u8 = 0x02 | 0x04;
    /// FF_SWISS。
    const SWISS: u8 = 0x20;
    /// FF_MODERN。
    const MODERN: u8 = 0x30;
    match (panose.family, panose.serif, fixed) {
        (2, 11, true) => Some(MODERN | OUTLINE),
        (2, 11, false) => Some(SWISS | OUTLINE | VARIABLE),
        (2, 0, true) => Some(OUTLINE),
        _ => None,
    }
}

/// 機械のフォントの tmPitchAndFamily: 既定の ANSI コードページ `code_page` の機械での [`pitch_and_family`] の値 `shape`。
///
/// Windows 実機 (guest/fontsubst.ja-golden の pitch): 932 の MS UI Gothic は、1252 (guest/sysfont.golden) の 0x27 ではなく 0x37
/// (族が FF_SWISS ではなく FF_MODERN)。
///
/// # 契約
/// - 後: 932 は FF_SWISS を FF_MODERN にした値、1252 は同じ値 @kani(gdi_system_pitch_on) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(u8, CodePage) -> u8)]
pub(super) const fn pitch_on(shape: u8, code_page: CodePage) -> u8 {
    match code_page {
        CodePage::Japanese if shape & 0xF0 == 0x20 => shape | 0x10,
        CodePage::Japanese | CodePage::Western => shape,
    }
}

/// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) と既定の ANSI コードページから。
///
/// # 契約
/// - 拒む: usFirstCharIndex が 0 でないか usLastCharIndex が 0xFF より小さい面は測っていないので `None`
/// - 後: 0・0xFF・既定の文字・2。既定の文字は 1252 なら 1 (Windows 実機 guest/sysfont.golden)、932 なら 0xA5 (U+FF65。guest/fontsubst.ja-golden) @kani(gdi_system_chars) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, CodePage) -> Option<[u8; 4]>)]
pub(super) const fn chars(range: CharRange, code_page: CodePage) -> Option<[u8; 4]> {
    let default = match code_page {
        CodePage::Japanese => 0xA5,
        CodePage::Western => 1,
    };
    if range.first == 0 && range.last >= 0xFF { Some([0, 0xFF, default, 2]) } else { None }
}

/// TEXTMETRICW の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) と頼んだ文字集合から。
///
/// Windows 実機 (guest/fontfilew.ja-golden、SHIFTJIS_CHARSET を頼んだ ＭＳ ゴシック と kz): 最初と最後は OS/2 のまま、
/// 既定の文字は U+FF65、区切りの文字は最初が 0 なら 2、0x20 なら 0x20。
///
/// # 契約
/// - 拒む: SHIFTJIS_CHARSET でない文字集合、最初が 0 と 0x20 でない面は測っていないので `None`
/// - 後: (最初, 最後, 0xFF65, 区切り) @kani(gdi_system_wide_chars) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, u8) -> Option<[u16; 4]>)]
pub(in crate::win::gdi32) const fn wide_chars(range: CharRange, charset: u8) -> Option<[u16; 4]> {
    if charset != SHIFTJIS_CHARSET {
        return None;
    }
    let brk = match range.first {
        0 => 2,
        0x20 => 0x20,
        _ => return None,
    };
    Some([range.first, range.last, 0xFF65, brk])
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
struct Sized<'a> {
    /// ファイル。
    file: &'a FontFile,
    /// 面。
    face: &'a Face,
    /// em の画素の数。
    ppem: u32,
    /// 太字を合成するか。
    bold: bool,
}

/// 論理フォント `logical` の面と大きさ。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、斜体 (`Styled`)、[`bold`] の拒む太さか太さ 400 でない面の太字か、傾きか、幅が 0 でも大きさの通りでもなければ (`Unmeasured`)、[`ppem`] の拒む高さ (`Unsized`)
/// - 後: 面と、em の画素の数と、太字を合成するか @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Sized, SystemError>)]
fn sized<'a>(files: &'a [FontFile], at: SystemFace, logical: &Font) -> Result<Sized<'a>, SystemError> {
    let file = files.get(at.file).ok_or(SystemError::NoFace)?;
    let face = file.faces.get(at.face).ok_or(SystemError::NoFace)?;
    if logical.is_italic() {
        return Err(SystemError::Styled);
    }
    let bold = bold(logical.weight()).filter(|bold| !bold || face.weight == 400).ok_or(SystemError::Unmeasured)?;
    let ppem = ppem(logical.effective_height(), face.line_is_em()).ok_or(SystemError::Unsized)?;
    let natural = i64::from(face.average_width).checked_mul(i64::from(ppem));
    let asked = i64::from(logical.width()).checked_mul(i64::from(face.upm));
    if logical.is_turned() || logical.width() != 0 && asked != natural {
        return Err(SystemError::Unmeasured);
    }
    Ok(Sized { file, face, ppem, bold })
}

impl Sized<'_> {
    /// 文字 `code` (Unicode の符号位置) のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`
    /// - 後: cmap のグリフの番号 @test(the_pgothic_advances_follow_hmtx)
    ///
    /// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u16, SystemError>)]
    fn glyph(&self, code: u32) -> Result<u16, SystemError> {
        self.face.cmap.iter().find(|(cp, _)| *cp == code).map(|(_, glyph)| *glyph).ok_or(SystemError::MissingGlyph)
    }

    /// em の単位の幅 `units` の画素の数。太字の合成は 1 画素広い。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`
    /// - 後: [`scaled`] の値に、太字なら 1 を足したもの @test(sake::guests textsys::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(&Self, u32) -> Result<i32, SystemError>)]
    fn widened(&self, units: u32) -> Result<i32, SystemError> {
        scaled(units, self.ppem, self.face.upm).and_then(|width| width.checked_add(i32::from(self.bold))).ok_or(SystemError::Unsized)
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
        let rows = |units: u32| scaled(units, self.ppem, self.face.upm).ok_or(SystemError::Unsized);
        Ok((rows(above)?, rows(below)?))
    }

    /// グリフ `glyph` の送り幅。
    ///
    /// # 契約
    /// - 拒む: hmtx が空なら `NoFace`、[`Sized::widened`] の拒むもの
    /// - 後: hmtx の送り幅の [`Sized::widened`]。等幅の面の全角 (xAvgCharWidth の 2 倍) は、画素にした半角の幅の 2 倍 (em が奇数の画素で em より 1 広い、Windows guest/textstrike.golden) @test(the_pgothic_advances_follow_hmtx) @test(sake::guests textstrike::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Result<i32, SystemError>)]
    fn advance(&self, glyph: u16) -> Result<i32, SystemError> {
        let units = self.face.advances.get(usize::from(glyph)).or(self.face.advances.last()).ok_or(SystemError::NoFace)?;
        let half = u32::try_from(self.face.average_width).map_err(|_| SystemError::Unmeasured)?;
        if self.face.fixed_pitch && half.checked_mul(2) == Some(u32::from(*units)) {
            let halves = scaled(half, self.ppem, self.face.upm).and_then(|half| half.checked_mul(2));
            return halves.and_then(|width| width.checked_add(i32::from(self.bold))).ok_or(SystemError::Unsized);
        }
        self.widened(u32::from(*units))
    }
}

/// 文字 `code` (Unicode の符号位置) の送り幅 (画素)。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、32 ビットに収まらなければ `Unsized`
/// - 後: hmtx の送り幅を [`scaled`] で大きさにした値 (Windows 実機 guest/sysfont.golden の widths・letters)。太字の合成は 1 広い @test(sake::guests sysfont::the_default_host_matches_windows) @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u32) -> Result<i32, SystemError>)]
pub(super) fn advance(files: &[FontFile], face: SystemFace, logical: &Font, code: u32) -> Result<i32, SystemError> {
    let found = sized(files, face, logical)?;
    found.advance(found.glyph(code)?)
}

/// 描く大きさの上限 (em の画素の数): 太字の合成と、そうでない面のまま。
const LARGEST_BOLD: u32 = 100;
/// 埋め込みのビットマップで描くと測った品質 (DEFAULT・NONANTIALIASED。guest/textstrike.golden で同じ画素)。
const STRIKE_QUALITIES: [u8; 2] = [0, 3];
const LARGEST: u32 = 200;
/// ClearType で描く品質 (DEFAULT・DRAFT・PROOF・CLEARTYPE・CLEARTYPE_NATURAL)。
pub(super) const CLEARTYPE_QUALITIES: [u8; 5] = [0, 1, 2, 5, 6];

/// 文字の列 `codes` (Unicode の符号位置) を描く並び: tmAscent・行の高さと、文字ごとの送り幅と画素。
///
/// Windows (guest/textstrike.golden): 面に埋め込みのビットマップがある大きさは、ビットマップの点をそのまま白黒で描き、送り幅は
/// ビットマップの寸法でなく hmtx の [`scaled`]。
///
/// # 契約
/// - 拒む: [`sized`]・[`metrics`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、埋め込みのビットマップの大きさで太字か [`STRIKE_QUALITIES`] でない品質かビットマップの無い文字、他の大きさで ClearType でない品質か、命令を使う大きさか、測った上限を超える大きさなら `Unmeasured`、輪郭を描けなければ `Undrawable`
/// - 後: 文字の順の送り幅と、埋め込みのビットマップか [`cleartype::image`] の像。基線から上 tmAscent・下 tmDescent の行だけを描く @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, &[u32]) -> Result<Line, SystemError>)]
pub(super) fn line(files: &[FontFile], face: SystemFace, logical: &Font, codes: &[u32]) -> Result<Line, SystemError> {
    let metrics = metrics(files, face, logical)?;
    let found = sized(files, face, logical)?;
    if found.face.has_strike(found.ppem) {
        if found.bold || !STRIKE_QUALITIES.contains(&logical.quality()) {
            return Err(SystemError::Unmeasured);
        }
        let dots = codes.iter().map(|&code| {
            let glyph = found.glyph(code)?;
            Ok((found.advance(glyph)?, found.file.bitmap(found.face, found.ppem, glyph).ok_or(SystemError::Unmeasured)?))
        });
        return Ok(Line { ascent: metrics.ascent, height: metrics.height, letters: Letters::Dots(dots.collect::<Result<_, SystemError>>()?) });
    }
    let largest = if found.bold { LARGEST_BOLD } else { LARGEST };
    if !CLEARTYPE_QUALITIES.contains(&logical.quality()) || !found.face.draws_plain_outlines(found.ppem) || found.ppem > largest {
        return Err(SystemError::Unmeasured);
    }
    let mut glyphs = Vec::with_capacity(codes.len());
    for &code in codes {
        let glyph = found.glyph(code)?;
        let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
        let image = cleartype::image(&contours, found.face.upm, |size| found.face.dropout(size), found.ppem, found.bold).ok_or(SystemError::Undrawable)?;
        glyphs.push((found.advance(glyph)?, image));
    }
    Ok(Line { ascent: metrics.ascent, height: metrics.height, letters: Letters::Images(glyphs) })
}

/// 描く文字の並び ([`line`])。
pub(super) struct Line {
    /// tmAscent。
    pub(super) ascent: i32,
    /// tmHeight。
    pub(super) height: i32,
    /// 文字。
    pub(super) letters: Letters,
}

/// 並べる文字ごとの、送り幅と画素。
pub(super) enum Letters {
    /// 埋め込みのビットマップの点 (白黒)。
    Dots(Vec<(i32, Bitmap)>),
    /// ClearType の濃さの像。
    Images(Vec<(i32, Image)>),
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

/// GetTextMetricsA の寸法。
///
/// Windows 実機 (guest/sysfont.golden): tmAscent は usWinAscent、tmDescent は usWinDescent を [`scaled`] で、
/// tmHeight はその和 (MS ゴシックの 32 と 96 画素では 1 多い)、tmInternalLeading は em との差、行間は 0、tmAveCharWidth は xAvgCharWidth、tmMaxCharWidth は head の xMax - xMin を [`scaled`] で。
/// 太字の合成 (guest/textsys.golden の metrics) は二つの幅が 1 広く、tmWeight は 700。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、下線か打ち消し線か、[`charset`] の拒む文字集合か、PANOSE か文字の範囲が測っていない形なら
///   `Unmeasured`、32 ビットに収まらなければ `Unsized`
/// - 後: 上の寸法と、tmCharSet は [`charset`] @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Metrics, SystemError>)]
pub(super) fn metrics(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<Metrics, SystemError> {
    let sized = sized(files, face, logical)?;
    let found = sized.face;
    if logical.is_decorated() {
        return Err(SystemError::Unmeasured);
    }
    let charset = charset(logical.charset(), face.code_page).ok_or(SystemError::Unmeasured)?;
    let units = |value: i32| u32::try_from(value).map_err(|_| SystemError::Unmeasured);
    let ppem = i32::try_from(sized.ppem).map_err(|_| SystemError::Unsized)?;
    let (ascent, descent) = sized.rows()?;
    let height = ascent.checked_add(descent).ok_or(SystemError::Unsized)?;
    let average = sized.widened(units(i32::from(found.average_width))?)?;
    let maximum = sized.widened(units(found.box_width)?)?;
    Ok(Metrics {
        height,
        ascent,
        descent,
        internal: height.checked_sub(ppem).ok_or(SystemError::Unsized)?,
        average,
        maximum,
        weight: i32::from(if sized.bold { BOLD_WEIGHT } else { found.weight }),
        chars: chars(found.char_range, face.code_page).ok_or(SystemError::Unmeasured)?,
        pitch_and_family: pitch_on(pitch_and_family(found.panose, found.fixed_pitch).ok_or(SystemError::Unmeasured)?, face.code_page),
        charset,
        char_range: found.char_range,
    })
}

/// GetTextFaceA が書く、論理フォント `logical` で選んだ面の名前 (既定の ANSI コードページのバイト)。
///
/// Windows 実機 (guest/sysfont.golden の face、guest/fontw.ja-golden と guest/fontsubst.ja-golden): FontSubstitutes の別名は頼んだ綴りのまま、
/// 他は面の、機械の言語 (932 は日本語、1252 は英語) の名前 1。
///
/// # 契約
/// - 拒む: 面が無ければ `NoFace`、名前をコードページのバイトにできなければ `Unmeasured`
/// - 後: 上の名前 @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontw_matches_japanese_windows) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 添字や名前はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Vec<u8>, SystemError>)]
pub(super) fn text_face(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<Vec<u8>, SystemError> {
    let found = files.get(face.file).and_then(|file| file.faces.get(face.face)).ok_or(SystemError::NoFace)?;
    let family = match (face.choice, face.code_page) {
        (Choice::Substituted, _) => return Ok(logical.name().to_vec()),
        (Choice::Named | Choice::Mapped, CodePage::Japanese) => &found.japanese,
        (Choice::Named | Choice::Mapped, CodePage::Western) => &found.english,
    };
    ansi(family, face.code_page).ok_or(SystemError::Unmeasured)
}

/// ダイアログのテンプレートの書体の論理フォントの lfPitchAndFamily: 面の名前 `choice` で選んだ、等幅か (`fixed`) の面。
///
/// Windows 実機 (guest/dlgpitch.ja-golden の pitch、別名は guest/fontsubst.ja-golden の dialog.*): 932 の DLGTEMPLATEEX (`extended`) で
/// 面の名前そのもの (英語でも日本語でも) なら FF_MODERN (0x30) と FIXED_PITCH (1) か VARIABLE_PITCH (2)。古い DLGTEMPLATE と、
/// 別名 (MS Shell Dlg) なら 0。DS_SHELLFONT の有る無しでは変わらない。
///
/// # 契約
/// - 後: 上の値。1252 は 0 (Windows guest/dxmenuja.golden) @kani(gdi_dialog_pitch) @test(sake::guests dlgpitch_matches_japanese_windows) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 選んだ訳とテンプレートの形と等幅かで分けるだけ
#[flux_rs::spec(fn(Choice, CodePage, bool, bool) -> u8)]
pub(super) const fn dialog_pitch(choice: Choice, code_page: CodePage, extended: bool, fixed: bool) -> u8 {
    match (choice, code_page) {
        (Choice::Named, CodePage::Japanese) if extended => if fixed { 0x31 } else { 0x32 },
        (Choice::Named | Choice::Substituted | Choice::Mapped, CodePage::Japanese | CodePage::Western) => 0,
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
