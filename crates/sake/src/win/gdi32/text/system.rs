//! システムのフォント: 機械のフォントのファイル ([`crate::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字の合成の寸法と画素は CI の Windows (guest/textsys.golden) で測った。斜体の合成と、測っていない形の面は `SystemError` で断る。

use super::bytecode::Ppem;
use self::shell::ShellFont;
use super::cleartype::{self, Image};
use super::font::Font;
use super::strike::{Dots, StrikeError};
use super::sysface::{CharRange, Face, FontFile, Panose};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::kernel32::codepage::cp932::{Encoded, encode, is_lead};
use crate::win::kernel32::codepage::{ansi, drawn_japanese, western_unit, wide};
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
    /// 頼んだ名前が、寸法は Tahoma で日本語の字をこの面につなぐ別名 MS Shell Dlg 2 ([`shell::ShellFont`])。
    Shell,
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
    /// 埋め込みビットマップを引けない。
    Strike(StrikeError),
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

/// 日本語版の機械のレジストリの FontSubstitutes: 別名 (大文字) と、それが指す面の名前 (大文字)。
///
/// MS Shell Dlg は日本語版 Windows 実機の値 (guest/fontsubst.ja-golden)。MS Shell Dlg 2 は、実機の値の Tahoma が sake の機械のフォントに
/// 無いので、実機が Tahoma に無い日本語の字を引く先 (FontLink の SystemLink の初め) の MS UI Gothic を指し、寸法は [`shell::ShellFont`] が決める。
const SUBSTITUTES_JAPANESE: [(&str, &str, Choice); 2] = [("MS SHELL DLG", "MS UI GOTHIC", Choice::Substituted), ("MS SHELL DLG 2", "MS UI GOTHIC", Choice::Shell)];

/// 名前の無いときに面を選ぶ、論理フォントの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Asked {
    /// lfCharSet。
    pub(super) charset: u8,
    /// lfPitchAndFamily。
    pub(super) pitch_and_family: u8,
}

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

/// 名前 `face` (既定の ANSI コードページ `code_page` のバイト、最初の NUL まで) の機械のフォントの面。無い名前は頼んだ欄 `asked` で選ぶ。
///
/// # 契約
/// - 拒む: コードページで読めない名前、どの面とも一致しない名前 ([`SUBSTITUTES_JAPANESE`] の別名と、932 で日本語の文字集合と測った
///   lfPitchAndFamily を頼んだ、機械に無い名前 ([`super::substitute::installed`]) を除く) なら `None`
/// - 後: 一致すれば [`named`] の面、932 の別名は指す面、932 で日本語の文字集合 ([`charset`]) を頼んだ機械に無い名前 (空の名前も) は
///   [`super::substitute::stand_in`] の面 @test(faces_are_found_by_every_spelling_of_their_name) @test(sake::guests fontsubst_matches_japanese_windows) @test(sake::guests facefall_matches_japanese_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[FontFile], &[u8], Asked, CodePage) -> Option<SystemFace>)]
pub(super) fn find(files: &[FontFile], face: &[u8], asked: Asked, code_page: CodePage) -> Option<SystemFace> {
    let name = face.split(|&byte| byte == 0).next().unwrap_or_default();
    let want: Vec<u16> = wide(name, code_page)?.into_iter().map(upper).collect();
    let of = |(file, face): (usize, usize), choice| SystemFace { file, face, code_page, choice };
    let target = |name: &str| named(files, &name.encode_utf16().collect::<Vec<u16>>());
    match code_page {
        CodePage::Western => named(files, &want).map(|at| of(at, Choice::Named)),
        CodePage::Japanese => {
            if let Some((_, to, choice)) = SUBSTITUTES_JAPANESE.iter().find(|(alias, _, _)| want.iter().copied().eq(alias.encode_utf16())) {
                return target(to).map(|at| of(at, *choice));
            }
            if let Some(at) = named(files, &want) {
                return Some(of(at, Choice::Named));
            }
            if charset(asked.charset, code_page) != Some(SHIFTJIS_CHARSET) || super::substitute::installed(&want) {
                return None;
            }
            target(super::substitute::stand_in(asked.pitch_and_family)?.name()).map(|at| of(at, Choice::Mapped))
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
    /// tmPitchAndFamily。
    pub pitch_and_family: u8,
    /// tmCharSet ([`charset`])。
    pub charset: u8,
    /// tmFirstChar などの出所。
    pub chars: Chars,
}

/// FW_BOLD: 太字を合成したフォントの tmWeight。
const BOLD_WEIGHT: u16 = 700;
/// つないだ別のフォントの字になる文字 (HALFWIDTH KATAKANA MIDDLE DOT)。
const LINKED_MIDDLE_DOT: u32 = 0xFF65;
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

/// 文字の寸法の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar の出所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chars {
    /// 面の OS/2 の文字の範囲。
    Range(CharRange),
    /// 実機の TEXTMETRICA で測った四つ (面のファイルの無い MS Shell Dlg 2)。
    Measured([u8; 4]),
}

impl Chars {
    /// TEXTMETRICA の四つ。
    ///
    /// # 契約
    /// - 拒む: [`chars`] の拒む範囲は `None`
    /// - 後: 範囲なら [`chars`]、測ったものはそのまま @kani(gdi_chars_of_a_measured_face)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, CodePage) -> Option<[u8; 4]>)]
    pub(super) const fn ansi(self, code_page: CodePage) -> Option<[u8; 4]> {
        match self {
            Chars::Range(range) => chars(range, code_page),
            Chars::Measured(measured) => Some(measured),
        }
    }

    /// TEXTMETRICW の四つ。
    ///
    /// # 契約
    /// - 拒む: [`wide_chars`] の拒む範囲と、TEXTMETRICA だけを測ったものは `None`
    /// - 後: 範囲なら [`wide_chars`] @kani(gdi_chars_of_a_measured_face)
    ///
    /// 篩型で絞らない: 整数は比べるだけ
    #[flux_rs::spec(fn(Self, u8, CodePage) -> Option<[u16; 4]>)]
    pub(super) const fn wide(self, charset: u8, code_page: CodePage) -> Option<[u16; 4]> {
        match self {
            Chars::Range(range) => wide_chars(range, charset, code_page),
            Chars::Measured(_) => None,
        }
    }
}

/// TEXTMETRICA の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) と既定の ANSI コードページから。
///
/// # 契約
/// - 拒む: usFirstCharIndex が 0 でないか usLastCharIndex が 0xFF より小さい面は測っていないので `None`
/// - 後: 0・0xFF・既定の文字・2。既定の文字は 1252 なら 1 (Windows 実機 guest/sysfont.golden)、932 なら 0xA5 (U+FF65。guest/fontsubst.ja-golden) @kani(gdi_system_chars) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontsubst_matches_japanese_windows)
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
/// Windows 実機 (guest/meiryow.ja-golden のメイリオ、guest/fontfilew.ja-golden の SHIFTJIS_CHARSET を頼んだ ＭＳ ゴシック と kz、guest/outlinetm.ja-golden の ANSI_CHARSET も頼んだ三つの面): 最初と最後は OS/2 のまま、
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
    /// 既定の ANSI コードページ。
    pub(super) code_page: CodePage,
    /// em の画素の数。
    pub(super) size: Ppem,
    /// 太字を合成するか。
    pub(super) bold: bool,
    /// 行と英字の寸法がこの面のものでない書体の、その寸法。
    pub(super) shell: Option<&'static ShellFont>,
}

/// 論理フォント `logical` の面と大きさ。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、斜体 (`Styled`)、[`bold`] の拒む太さか太さ 400 でない面の太字か、傾きか、[`across`] の拒む幅か、幅を頼んだ MS Shell Dlg 2 か、[`ShellFont::of`] の拒む高さ (`Unmeasured`)、[`ppem`] の拒む高さ (`Unsized`)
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
    let height = logical.effective_height();
    let (tall, shell) = match at.choice {
        // 幅を頼んだものは測っていない。
        Choice::Shell if logical.width() != 0 => return Err(SystemError::Unmeasured),
        Choice::Shell => {
            let shell = ShellFont::of(height, bold)?;
            (shell.linked, Some(shell))
        }
        Choice::Named | Choice::Substituted | Choice::Mapped => (ppem(height, face.line_is_em()).ok_or(SystemError::Unsized)?, None),
    };
    let wide = across(logical.width(), tall, face.average_width, face.upm).ok_or(SystemError::Unmeasured)?;
    Ok(Sized { file, face, code_page: at.code_page, size: Ppem { wide, tall }, bold, shell })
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
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`、[`Sized::units`]・[`Sized::widened`]・[`Sized::designed`] の拒むもの、LTSH の無い可変の幅の面は `Unmeasured`
    /// - 後: cmap のグリフの番号と、その送り幅。MS Shell Dlg 2 の英字は [`ShellFont::letter`]。可変の幅の面の、比例し始める大きさ ([`hinted`]) より下は [`Sized::designed`]、他は [`doubles`] による [`Sized::widened`] @test(the_pgothic_advances_follow_hmtx) @test(sake::guests kanawidth_matches_japanese_windows) @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests glyphadvance::the_default_host_matches_windows) @test(sake::guests glyphdense_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<(u16, i32), SystemError>)]
    pub(super) fn placed(&self, code: u32) -> Result<(u16, i32), SystemError> {
        let glyph = self.glyph(code)?;
        if let Some(width) = self.shell.and_then(|shell| shell.letter(code)) {
            return Ok((glyph, width));
        }
        if self.instructed(glyph)? {
            return Ok((glyph, self.designed(glyph)?));
        }
        let units = u32::from(self.units(glyph)?);
        Ok((glyph, self.widened(units, doubles(code, double_byte(code), self.code_page))?))
    }

    /// グリフ `glyph` の送り幅が、この大きさでは hmtx に比例しないか。
    ///
    /// # 契約
    /// - 拒む: LTSH の無い可変の幅の面は `Unmeasured`
    /// - 後: 可変の幅の面で、比例し始める大きさ ([`hinted`]) より下なら真 @test(sake::guests kanawidth_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Result<bool, SystemError>)]
    fn instructed(&self, glyph: u16) -> Result<bool, SystemError> {
        Ok(!self.face.fixed_pitch && hinted(self.size.wide, self.file.linear_from(self.face, glyph).ok_or(SystemError::Unmeasured)?))
    }

    /// 輪郭から描いたグリフ `glyph` の進み (GLYPHMETRICS の gmCellIncX)。`advance` は文字列に描くときの送り幅 ([`Sized::placed`])。
    ///
    /// Windows 実機 (808、guest/glyphchar.ja-golden の 18 画素の MS PGothic の U+FF7A): 埋め込みビットマップの像の送り幅は 10 でも、進みは輪郭の命令の送り幅の 9。
    ///
    /// # 契約
    /// - 拒む: LTSH の無い可変の幅の面は `Unmeasured`、太字の幅が溢れれば `Undrawable`
    /// - 後: hmtx に比例しない大きさでは、命令の送り幅 `outline` (太字は 1 画素広い)、他は `advance` @test(sake::guests glyphchar_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(&Self, u16, i32, i32) -> Result<i32, SystemError>)]
    pub(super) fn outlined(&self, glyph: u16, outline: i32, advance: i32) -> Result<i32, SystemError> {
        if self.instructed(glyph)? { outline.checked_add(i32::from(self.bold)).ok_or(SystemError::Undrawable) } else { Ok(advance) }
    }

    /// 面に無い文字の代わりに描くグリフの番号と送り幅: 既定の文字 (U+FF65) の、面のファイルのグリフ。
    ///
    /// # 契約
    /// - 拒む: [`Sized::placed`] の拒むもの
    /// - 後: 半角の中点のグリフと、その送り幅 @test(sake::guests glyphchar_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 引数は大きさを決めた面だけ
    #[flux_rs::spec(fn(&Self) -> Result<(u16, i32), SystemError>)]
    pub(super) fn undefined(&self) -> Result<(u16, i32), SystemError> {
        self.placed(LINKED_MIDDLE_DOT)
    }

    /// 大きさに比例しないグリフ `glyph` の送り幅: 埋め込みビットマップの像の送り幅、像が無ければ字の命令 (TrueType の hinting) の決める送り幅。
    ///
    /// Windows 実機 (guest/kanawidth.ja-golden の MS PGothic): 10 から 22 画素は像の送り幅、像の無い 23 画素からは命令の送り幅。
    /// 太字の合成は像のある大きさでも 1 画素広い (guest/glyphforms.golden の 24 画素の太さ 700、guest/widedbcs.golden)。
    ///
    /// # 契約
    /// - 拒む: 読めないビットマップは `Strike`、命令を実行できなければ `Undrawable`
    /// - 後: 像か命令の送り幅に、太字なら 1 を足したもの @test(sake::guests kanawidth_matches_japanese_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests widedbcs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Result<i32, SystemError>)]
    fn designed(&self, glyph: u16) -> Result<i32, SystemError> {
        let strikes = self.face.bitmaps.and_then(|index| self.file.strikes.get(index)).zip(self.size.square());
        let advance = match strikes.map_or(Err(StrikeError::NoStrike), |(strikes, ppem)| strikes.dots(ppem, glyph)) {
            Ok(dots) => i32::from(dots.advance),
            Err(StrikeError::NoStrike | StrikeError::NoGlyph) => self.file.hinted(self.face, glyph, self.size).ok_or(SystemError::Undrawable)?.advance,
            Err(error @ StrikeError::Unreadable) => return Err(SystemError::Strike(error)),
        };
        advance.checked_add(i32::from(self.bold)).ok_or(SystemError::Unsized)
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
    /// - 後: usWinAscent と usWinDescent の [`scaled`]、MS Shell Dlg 2 は [`ShellFont`] の値 @test(sake::guests textsys::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 寸法はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(&Self) -> Result<(i32, i32), SystemError>)]
    fn rows(&self) -> Result<(i32, i32), SystemError> {
        if let Some(shell) = self.shell {
            return Ok((shell.ascent, shell.descent));
        }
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

/// GetGlyphOutlineA の文字の引数を、文字集合のコードページのバイトの列として読んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelled {
    /// 1 バイトの字。
    One(u8),
    /// 2 バイトの字 (後のバイトは 0 でない)。
    Pair([u8; 2]),
    /// 先のバイトだけで、後のバイトが 0。
    Cut,
}

impl Spelled {
    /// 文字の引数 `ch` を文字集合 `charset` (ANSI_CHARSET か SHIFTJIS_CHARSET、[`charset`]) で読む。
    ///
    /// Windows 実機 (808、guest/glyphchar.ja-golden): 上の 16 ビットは見ない。SHIFTJIS_CHARSET で、上のバイトが 932 の先のバイトなら
    /// 2 バイトの字で、他は上のバイトも見ない (char を符号付きのまま広げた 0xFFBA は 0xBA と同じ)。
    ///
    /// # 契約
    /// - 後: 上の読み方 @kani(gdi_system_spelled) @test(sake::guests glyphchar_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (バイトに分けるだけ)
    #[flux_rs::spec(fn(u32, u8) -> Self)]
    pub(super) const fn of(ch: u32, charset: u8) -> Spelled {
        let [low, high, _, _] = ch.to_le_bytes();
        match (charset, high, low) {
            (SHIFTJIS_CHARSET, high, 0) if is_lead(high) => Spelled::Cut,
            (SHIFTJIS_CHARSET, high, low) if is_lead(high) => Spelled::Pair([high, low]),
            (_, _, low) => Spelled::One(low),
        }
    }

    /// 文字集合 `charset` での符号位置。
    ///
    /// # 契約
    /// - 拒む: 後のバイトの無い字は文字にならないので `None`
    /// - 後: SHIFTJIS_CHARSET は 932、他は 1252 で読んだ字 (932 に無い並びと先のバイトだけの字は U+30FB) @test(sake::guests glyphchar_matches_japanese_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Self, u8) -> Option<u32>)]
    pub(super) fn code(self, charset: u8) -> Option<u32> {
        let units = match (self, charset) {
            (Spelled::Cut, _) => return None,
            (Spelled::One(byte), SHIFTJIS_CHARSET) => drawn_japanese(&[byte]),
            (Spelled::Pair(pair), _) => drawn_japanese(&pair),
            (Spelled::One(byte), _) => return Some(u32::from(western_unit(byte))),
        };
        units?.first().copied().map(u32::from)
    }
}

/// 文字 `code` (Unicode の符号位置) の送り幅 (画素)。
///
/// # 契約
/// - 拒む: [`sized`] と [`Sized::placed`] の拒むもの
/// - 後: hmtx の送り幅を [`scaled`] で大きさにした値 (Windows 実機 guest/sysfont.golden の widths・letters、guest/strikes.golden)。太字の合成は 1 広い @test(sake::guests sysfont::the_default_host_matches_windows) @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u32) -> Result<i32, SystemError>)]
pub(super) fn advance(files: &[FontFile], face: SystemFace, logical: &Font, code: u32) -> Result<i32, SystemError> {
    sized(files, face, logical)?.placed(code).map(|(_, width)| width)
}

/// 可変の幅の面のグリフの送り幅が、em が `ppem` 画素の大きさで hmtx の値に比例しないか。`linear` は比例し始める大きさ (LTSH の yPels)。
///
/// Windows 実機 (guest/kanawidth.ja-golden、msgothic.ttc の可変の幅の面の 8 から 32 画素): LTSH の yPels から上で大きさに比例し、
/// 下では像か字の命令が決める ([`Sized::designed`])。
///
/// # 契約
/// - 後: `ppem` が `linear` より小さければ真 @kani(gdi_system_hinted) @test(sake::guests kanawidth_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u8) -> bool)]
pub(super) fn hinted(ppem: u32, linear: u8) -> bool {
    ppem < u32::from(linear)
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
    match face.cmap.get(at) {
        Some((have, glyph)) if *have == code => Some(*glyph),
        Some(_) | None => None,
    }
}

/// 描く大きさの上限 (em の画素の数): 太字の合成と、そうでない面のまま。
const LARGEST_BOLD: u32 = 100;
const LARGEST: u32 = 200;
/// ClearType で描く品質 (DEFAULT・DRAFT・PROOF・CLEARTYPE・CLEARTYPE_NATURAL)。
pub(super) const CLEARTYPE_QUALITIES: [u8; 5] = [0, 1, 2, 5, 6];

/// 品質 `quality` のフォントを、埋め込みのビットマップのある大きさでビットマップの点で描くか。`gray` はその大きさで面の gasp が灰色の
/// なめらかさを許すか ([`Face::grays`])。
///
/// # 契約
/// - 後: ANTIALIASED (4) は gasp が灰色を許さない大きさだけ、他の 0 から 6 は必ず描く。7 からは測っていないので偽 @test(sake::guests textstrike::the_default_host_matches_windows) @test(the_antialiased_quality_follows_the_gasp_table)
///
/// 篩型で絞らない: 品質はどの値でも (場合を分けるだけ)
#[flux_rs::spec(fn(u8, Option<bool>) -> bool)]
pub(super) const fn draws_strike(quality: u8, gray: Option<bool>) -> bool {
    match quality {
        0..=3 | 5 | 6 => true,
        4 => matches!(gray, Some(false)),
        7..=u8::MAX => false,
    }
}

/// 文字の列 `codes` (Unicode の符号位置) を描く並び: tmAscent・行の高さと、文字ごとの送り幅と画素。
///
/// Windows (guest/textstrike.golden): 面に埋め込みのビットマップがある大きさは、ビットマップの点をそのまま白黒で描き、送り幅は
/// ビットマップの寸法でなく hmtx の [`scaled`]。
///
/// # 契約
/// - 拒む: [`sized`]・[`metrics`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、埋め込みのビットマップの大きさで太字か [`draws_strike`] の描かない品質なら `Unmeasured`、ビットマップを引けない文字は `Strike`、他の大きさで ClearType でない品質か、命令を使う大きさか、横と縦の違う大きさか、測った上限を超える大きさなら `Unmeasured`、輪郭を描けなければ `Undrawable`
/// - 後: 文字の順の送り幅と、埋め込みのビットマップか [`cleartype::image`] の像。基線から上 tmAscent・下 tmDescent の行だけを描く @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, &[u32]) -> Result<Line, SystemError>)]
pub(super) fn line(files: &[FontFile], face: SystemFace, logical: &Font, codes: &[u32]) -> Result<Line, SystemError> {
    let metrics = metrics(files, face, logical)?;
    let found = sized(files, face, logical)?;
    let ppem = found.size.square().ok_or(SystemError::Unmeasured)?;
    if found.face.has_strike(ppem) {
        if found.bold || !draws_strike(logical.quality(), found.face.grays(ppem)) {
            return Err(SystemError::Unmeasured);
        }
        let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index)).ok_or(SystemError::Strike(StrikeError::NoStrike))?;
        let dots = codes.iter().map(|&code| {
            let (glyph, step) = found.placed(code)?;
            Ok((step, strikes.dots(ppem, glyph).map_err(SystemError::Strike)?))
        });
        return Ok(Line { ascent: metrics.ascent, height: metrics.height, letters: Letters::Dots(dots.collect::<Result<_, SystemError>>()?) });
    }
    let largest = if found.bold { LARGEST_BOLD } else { LARGEST };
    if !CLEARTYPE_QUALITIES.contains(&logical.quality()) || !found.face.draws_plain_outlines(ppem) || ppem > largest {
        return Err(SystemError::Unmeasured);
    }
    let mut glyphs = Vec::with_capacity(codes.len());
    for &code in codes {
        let (glyph, step) = found.placed(code)?;
        let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
        let image = cleartype::image(&contours, found.face.upm, |size| found.face.dropout(size), ppem, found.bold).ok_or(SystemError::Undrawable)?;
        glyphs.push((step, image));
    }
    Ok(Line { ascent: metrics.ascent, height: metrics.height, letters: Letters::Images(glyphs) })
}

/// 描く文字の並び ([`line`] の濃さの像か、[`bilevel::line`] の画素)。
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
    Dots(Vec<(i32, Dots)>),
    /// ClearType の濃さの像。
    Images(Vec<(i32, Image)>),
    /// 平滑化しない輪郭の灯す画素の (列, 行)。行は基線のすぐ下が 0 ([`bilevel::line`])。
    Lit(Vec<(i32, Vec<(i64, i64)>)>),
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

/// 面に無い文字 `code` を、つないだ別のフォントでなく、面の既定の文字のグリフ ([`Sized::undefined`]) で描くか。
///
/// Windows 実機 (808、guest/glyphchar.ja-golden): 制御文字と、932 の対応の無いバイトの私用領域の字 (U+F8F0 から U+F8F3) は既定の文字。
/// 0x02・0x0C・0x7F は、つないだ別のフォントの空白のグリフ。
///
/// # 契約
/// - 後: 上の範囲なら真 @kani(gdi_system_undrawn) @test(sake::guests glyphchar_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (範囲で分けるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn is_undefined(code: u32) -> bool {
    matches!(code, 0x01 | 0x03..=0x0B | 0x0E..=0x1F | 0x80..=0x9F | 0xF8F0..=0xF8F3)
}

/// 文字 `code` の形を、Windows が面 `face` のファイルのグリフから描くか。
///
/// Windows 実機: 半角の中点 (U+FF65) だけは、面のグリフ (四角) でなく、つないだ別のフォントの点を描く。日本語版 (808、guest/glyphsweep.h と
/// guest/glyphchar.c の測り) ではどの面でも。既定の ANSI コードページが 1252 の Windows (guest/glyphhash.golden) では、可変の幅の面は自分のグリフを描く。
///
/// # 契約
/// - 後: U+FF65 で、等幅の面か既定の ANSI コードページ `code_page` が 932 なら偽 @test(the_linked_middle_dot_is_refused) @test(sake::guests glyphhash::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Face, u32, crate::run::CodePage) -> bool)]
pub(super) const fn draws_own_glyph(face: &Face, code: u32, code_page: crate::run::CodePage) -> bool {
    match code_page {
        crate::run::CodePage::Japanese => code != LINKED_MIDDLE_DOT,
        crate::run::CodePage::Western => !(face.fixed_pitch && code == LINKED_MIDDLE_DOT),
    }
}

/// GetTextMetricsA の寸法。
///
/// Windows 実機 (guest/sysfont.golden): tmAscent は usWinAscent、tmDescent は usWinDescent を [`scaled`] で、
/// tmHeight はその和 (MS ゴシックの 32 と 96 画素では 1 多い)、tmInternalLeading は em との差、行間は 0、tmAveCharWidth は xAvgCharWidth、tmMaxCharWidth は head の xMax - xMin を [`scaled`] で。
/// 太字の合成 (guest/textsys.golden の metrics) は二つの幅が 1 広く、tmWeight は 700。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、下線か打ち消し線か、[`charset`] の拒む文字集合か、PANOSE が測っていない形なら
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
    let ppem = i32::try_from(sized.size.tall).map_err(|_| SystemError::Unsized)?;
    let (ascent, descent) = sized.rows()?;
    let height = ascent.checked_add(descent).ok_or(SystemError::Unsized)?;
    if let Some(shell) = sized.shell {
        return Ok(Metrics {
            height,
            ascent,
            descent,
            internal: shell.internal,
            average: shell.average,
            maximum: shell.maximum,
            weight: i32::from(if sized.bold { BOLD_WEIGHT } else { found.weight }),
            pitch_and_family: ShellFont::PITCH,
            charset,
            chars: Chars::Measured(ShellFont::CHARS),
        });
    }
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
        pitch_and_family: pitch_and_family(found.panose, found.fixed_pitch, face.code_page).ok_or(SystemError::Unmeasured)?,
        charset,
        chars: Chars::Range(found.char_range),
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
    let found = face_of(files, face)?;
    let family = match (face.choice, face.code_page) {
        (Choice::Substituted | Choice::Shell, _) => return Ok(logical.name().to_vec()),
        (Choice::Named | Choice::Mapped, CodePage::Japanese) => &found.japanese,
        (Choice::Named | Choice::Mapped, CodePage::Western) => &found.english,
    };
    ansi(family, face.code_page).ok_or(SystemError::Unmeasured)
}

/// ダイアログのテンプレートの書体の論理フォントの lfPitchAndFamily: 面の名前 `choice` で選んだ、行の幅が可変の (`fixed` でない) 面。
///
/// Windows 実機 (guest/fontsubst.ja-golden の dialog.* の pitch): 932 で面の名前そのもの (MS UI Gothic) なら 0x32 (VARIABLE_PITCH |
/// FF_MODERN)、別名 (MS Shell Dlg) なら 0。
///
/// # 契約
/// - 拒む: 932 の等幅の面は測っていないので `None`
/// - 後: 上の値。1252 は 0 (Windows guest/dxmenuja.golden) @kani(gdi_dialog_pitch) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 選んだ訳と等幅かで分けるだけ
#[flux_rs::spec(fn(Choice, CodePage, bool) -> Option<u8>)]
pub(super) const fn dialog_pitch(choice: Choice, code_page: CodePage, fixed: bool) -> Option<u8> {
    match (choice, code_page, fixed) {
        (Choice::Named, CodePage::Japanese, true) => None,
        (Choice::Named, CodePage::Japanese, false) => Some(0x32),
        (Choice::Substituted | Choice::Shell | Choice::Mapped, CodePage::Japanese, _) | (_, CodePage::Western, _) => Some(0),
    }
}

pub(super) mod bilevel;
mod shell;

#[cfg(test)]
pub(super) mod tests;

#[cfg(kani)]
mod proofs;
