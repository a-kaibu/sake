//! システムのフォント: 機械のフォントのファイル ([`sake::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字の合成の寸法と画素は CI の Windows (guest/textsys.golden) で測った。斜体の合成と、測っていない形の面は `SystemError` で断る。

use sake_save::Save;
use super::bytecode::Ppem;
pub(crate) use self::chars::{Chars, wide_chars};
pub(super) use self::letter::Letter;
use self::shell::ShellFont;
use super::cleartype::{self, Image};
use sake_font::cleartype::Dropout;
use super::font::{Font, Glyphs};
use super::strike::{Dots, StrikeError};
use super::sysface::{Face, FontFile, Panose};
use sake::run::CodePage;
use sake::win::kernel32::codepage::cp932::{Encoded, encode, is_lead};
use sake::win::kernel32::codepage::{ansi, western_unit, wide};
use sake_kernel32::codepage::drawn_japanese;
use sake_kernel32_core::ctype::upper;

/// 機械のフォントの面 (Gdi の system のファイルの添字と、その中の面の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SystemFace {
    /// ファイルの添字。
    #[save(1)]
    pub file: usize,
    /// ファイルの中の面の添字。
    #[save(2)]
    pub face: usize,
    /// 面を選んだ機械の既定の ANSI コードページ (文字集合と TEXTMETRIC の文字と形を決める)。
    #[save(3)]
    pub code_page: CodePage,
    /// 面を選んだ訳。
    #[save(4)]
    pub choice: Choice,
}

/// 機械のフォントの面を選んだ訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Choice {
    /// 頼んだ名前が面の名前。
    #[save(1)]
    Named,
    /// 頼んだ名前がレジストリの FontSubstitutes の別名。
    #[save(2)]
    Substituted,
    /// 頼んだ名前が、寸法は Tahoma で日本語の字をこの面につなぐ別名 MS Shell Dlg 2 ([`shell::ShellFont`])。
    #[save(3)]
    Shell,
    /// 頼んだ名前の面が無く、文字集合で選んだ。
    #[save(4)]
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

/// 日本語版の機械のレジストリの FontSubstitutes: 別名 (大文字) と、それが指す面の名前 (大文字)。
///
/// MS Shell Dlg は日本語版 Windows 実機の値 (guest/fontsubst.ja-golden)。MS Shell Dlg 2 は、実機の値の Tahoma が sake の機械のフォントに
/// 無いので、実機が Tahoma に無い日本語の字を引く先 (FontLink の SystemLink の初め) の MS UI Gothic を指し、寸法は [`shell::ShellFont`] が決める。
const SUBSTITUTES_JAPANESE: [(&str, &str, Choice); 2] = [("MS SHELL DLG", "MS UI GOTHIC", Choice::Substituted), ("MS SHELL DLG 2", "MS UI GOTHIC", Choice::Shell)];

/// 欧米の版の機械のレジストリの FontSubstitutes。MS Shell Dlg は CI の Windows Server 2025 の値 (guest/dlghelp.golden の寸法)。
const SUBSTITUTES_WESTERN: [(&str, &str, Choice); 1] = [("MS SHELL DLG", "MICROSOFT SANS SERIF", Choice::Substituted)];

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
pub(super) fn named(files: &[FontFile], want: &[u16]) -> Option<(usize, usize)> {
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
/// - 後: 一致すれば [`named`] の面、別名 ([`SUBSTITUTES_WESTERN`]・[`SUBSTITUTES_JAPANESE`]) は指す面 @test(sake::guests dlghelp::the_default_host_matches_windows)、932 で日本語の文字集合 ([`charset`]) を頼んだ機械に無い名前 (空の名前も) は
///   [`super::substitute::stand_in`] の面 @test(faces_are_found_by_every_spelling_of_their_name) @test(sake::guests fontsubst_matches_japanese_windows) @test(sake::guests facefall_matches_japanese_windows)
pub(super) fn find(files: &[FontFile], face: &[u8], asked: Asked, code_page: CodePage) -> Option<SystemFace> {
    let name = face.split(|&byte| byte == 0).next().unwrap_or_default();
    let want: Vec<u16> = wide(name, code_page)?.into_iter().map(upper).collect();
    if let Some(face) = held(files, &want, code_page) {
        return Some(face);
    }
    match code_page {
        CodePage::Western => None,
        CodePage::Japanese => {
            if charset(asked.charset, code_page) != Some(SHIFTJIS_CHARSET) || super::substitute::installed(&want) {
                return None;
            }
            let (file, face) = named(files, &units(super::substitute::stand_in(asked.pitch_and_family)?.name()))?;
            Some(SystemFace { file, face, code_page, choice: Choice::Mapped })
        }
    }
}

/// 名前の UTF-16。
///
/// # 契約
/// - 後: `name` の UTF-16 @test(faces_are_found_by_every_spelling_of_their_name)
fn units(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

/// 大文字の UTF-16 の名前 `want` で選べる、受け取ったファイルの面 (機械に無い名前の代わりの面を除く)。
///
/// [`find`] が名前で面を選ぶのも、書体の列挙が一覧に出すかを決めるのも、この一つの答えによる (一覧に出した書体を選べば必ず面が有る)。
///
/// # 契約
/// - 拒む: 932 の別名 ([`SUBSTITUTES_JAPANESE`]) でも、ファイルの面の綴り ([`named`]) でもなければ `None`
/// - 後: 932 の別名は指す面、他は一致する面 @test(faces_are_found_by_every_spelling_of_their_name) @test(every_listed_face_is_found_by_its_name)
pub(super) fn held(files: &[FontFile], want: &[u16], code_page: CodePage) -> Option<SystemFace> {
    let of = |(file, face): (usize, usize), choice| SystemFace { file, face, code_page, choice };
    let substitutes: &[(&str, &str, Choice)] = match code_page {
        CodePage::Western => &SUBSTITUTES_WESTERN,
        CodePage::Japanese => &SUBSTITUTES_JAPANESE,
    };
    let alias = substitutes.iter().find(|(alias, _, _)| want.iter().copied().eq(alias.encode_utf16()));
    match alias {
        Some((_, to, choice)) => named(files, &units(to)).map(|at| of(at, *choice)),
        None => named(files, want).map(|at| of(at, Choice::Named)),
    }
}

/// 論理フォントの高さ `height` (lfHeight) の em の画素の数。
///
/// # 契約
/// - 拒む: 0 か、正の高さで行の高さ (usWinAscent + usWinDescent) が em の単位と違う面なら `None`
/// - 後: 負の高さはその大きさ、正の高さ (行の高さ) は行の高さ = em の面ではその大きさ @kani(gdi_system_ppem)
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
/// - 拒む: ANSI_CHARSET・SHIFTJIS_CHARSET・DEFAULT_CHARSET の他は測っていないので `None`
/// - 後: ANSI_CHARSET と SHIFTJIS_CHARSET はそのまま、DEFAULT_CHARSET は 932 なら SHIFTJIS_CHARSET、1252 なら ANSI_CHARSET @kani(gdi_system_charset) @test(sake::guests fontsubst_matches_japanese_windows)
pub(super) const fn charset(asked: u8, code_page: CodePage) -> Option<u8> {
    match (asked, code_page) {
        (ANSI_CHARSET | SHIFTJIS_CHARSET, CodePage::Japanese | CodePage::Western) => Some(asked),
        (DEFAULT_CHARSET, CodePage::Japanese) => Some(SHIFTJIS_CHARSET),
        (DEFAULT_CHARSET, CodePage::Western) => Some(ANSI_CHARSET),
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
pub(crate) const fn pitch_and_family(panose: Panose, fixed: bool, code_page: CodePage) -> Option<u8> {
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

/// 面 `face`。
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
        Choice::Named | Choice::Mapped => (ppem(height, face.line_is_em()).ok_or(SystemError::Unsized)?, None),
        Choice::Substituted => {
            let asked = ppem(height, face.line_is_em()).ok_or(SystemError::Unsized)?;
            (if at.code_page == CodePage::Western && logical.width() == 0 { western_dialog_ppem(asked) } else { asked }, None)
        }
    };
    let wide = across(logical.width(), tall, face.average_width, face.upm).ok_or(SystemError::Unmeasured)?;
    Ok(Sized { file, face, code_page: at.code_page, size: Ppem { wide, tall }, bold, shell })
}

/// 欧米の版の MS Shell Dlg (別名は一つ、[`SUBSTITUTES_WESTERN`]) の、頼んだ em の画素の数 `asked` の字の em の画素の数。
///
/// Windows (guest/shellsnap.golden): 9 から 12 は 11、13 から 15 は 13 の字の寸法と画素で、"Microsoft Sans Serif" を直接頼むと頼んだ大きさのまま。
///
/// # 契約
/// - 後: 9 から 12 は 11、13 から 15 は 13、他はそのまま @test(sake::guests shellsnap::the_default_host_matches_windows)
const fn western_dialog_ppem(asked: u32) -> u32 {
    match asked {
        9..=12 => 11,
        13..=15 => 13,
        other => other,
    }
}

/// 横の em の画素の数: 論理フォントの幅 `width` が 0 なら縦 `y` と同じ、正なら平均の幅が `width` 画素になる大きさ。
///
/// # 契約
/// - 拒む: 負の幅か、割り切れない大きさ (測っていない) か、平均の幅が正でなければ `None`
/// - 後: 平均の幅 `average` (em の単位 `upm`) が `width` 画素ちょうどになる em の画素の数 @kani(gdi_system_across) @test(sake::guests glyphbold_matches_japanese_windows)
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
    pub(super) fn placed(&self, code: u32) -> Result<(u16, i32), SystemError> {
        let glyph = self.glyph(code)?;
        if let Some(width) = self.shell.and_then(|shell| shell.letter(code)) {
            return Ok((glyph, width));
        }
        Ok((glyph, self.stepped(glyph, doubles(code, double_byte(code), self.code_page))?))
    }

    /// 行の高さ (tmHeight)。
    ///
    /// # 契約
    /// - 拒む: [`Sized::rows`] の拒むもの、32 ビットに収まらなければ `Unsized`
    /// - 後: 行の上と下の画素の数の和 @test(the_pgothic_dialog_font_has_measured_base_units)
    pub(super) fn height(&self) -> Result<i32, SystemError> {
        let (ascent, descent) = self.rows()?;
        ascent.checked_add(descent).ok_or(SystemError::Unsized)
    }

    /// グリフ `glyph` の送り幅。`doubled` は、等幅の面の全角を半角の画素の数の 2 倍にするか ([`doubles`])。文字の分からないグリフなら `None`。
    ///
    /// # 契約
    /// - 拒む: [`Sized::units`]・[`Sized::widened`]・[`Sized::designed`] の拒むもの、LTSH の無い可変の幅の面は `Unmeasured`
    /// - 後: em の単位で幅の無いグリフは (太字でも) 0、可変の幅の面の、比例し始める大きさ ([`hinted`]) より下は [`Sized::designed`]、他は [`Sized::widened`] @test(sake::guests textwide::the_default_host_matches_windows) @test(sake::guests kanawidth_matches_japanese_windows)
    pub(super) fn stepped(&self, glyph: u16, doubled: Option<bool>) -> Result<i32, SystemError> {
        if self.units(glyph)? == 0 {
            return Ok(0);
        }
        if self.instructed(glyph)? {
            return self.designed(glyph);
        }
        self.widened(u32::from(self.units(glyph)?), doubled)
    }

    /// グリフ `glyph` の送り幅が、この大きさでは hmtx に比例しないか。
    ///
    /// # 契約
    /// - 拒む: LTSH の無い可変の幅の面は `Unmeasured`
    /// - 後: 可変の幅の面で、比例し始める大きさ ([`hinted`]) より下なら真 @test(sake::guests kanawidth_matches_japanese_windows)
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
    pub(super) fn outlined(&self, glyph: u16, outline: i32, advance: i32) -> Result<i32, SystemError> {
        if self.instructed(glyph)? { self.emboldened(outline).ok_or(SystemError::Undrawable) } else { Ok(advance) }
    }

    /// 面に無い文字の代わりに描くグリフの番号と送り幅: 既定の文字 (U+FF65) の、面のファイルのグリフ。
    ///
    /// # 契約
    /// - 拒む: [`Sized::placed`] の拒むもの
    /// - 後: 半角の中点のグリフと、その送り幅 @test(sake::guests glyphchar_matches_japanese_windows)
    pub(super) fn undefined(&self) -> Result<(u16, i32), SystemError> {
        self.placed(LINKED_MIDDLE_DOT)
    }

    /// 大きさに比例しないグリフ `glyph` の送り幅: 埋め込みビットマップの像の送り幅、像が無ければ字の命令 (TrueType の hinting) の決める送り幅。
    ///
    /// Windows 実機 (guest/kanawidth.ja-golden の MS PGothic): 10 から 22 画素は像の送り幅、像の無い 23 画素からは命令の送り幅。
    /// 太字の合成は像のある大きさでも 1 画素広い (guest/glyphforms.golden の 24 画素の太さ 700、guest/widedbcs.golden、guest/wiztext.ja-golden の 12 と 16 画素の像)。
    ///
    /// # 契約
    /// - 拒む: 読めないビットマップは `Strike`、命令を実行できなければ `Undrawable`
    /// - 後: 像か命令の送り幅に、[`Sized::emboldened`] の太字の分を足したもの @test(sake::guests kanawidth_matches_japanese_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests widedbcs::the_default_host_matches_windows) @test(sake::wizard wiztext_matches_japanese_windows)
    fn designed(&self, glyph: u16) -> Result<i32, SystemError> {
        let strikes = self.face.bitmaps.and_then(|index| self.file.strikes.get(index)).zip(self.size.square());
        let advance = match strikes.map_or(Err(StrikeError::NoStrike), |(strikes, ppem)| strikes.dots(ppem, glyph)) {
            Ok(dots) => i32::from(dots.advance),
            // 命令を実行できない面 (Segoe UI) は、命令の決めた幅を書いた hdmx から引く。
            Err(StrikeError::NoStrike | StrikeError::NoGlyph) => match self.file.hinted(self.face, glyph, self.size) {
                Some(hinted) => hinted.advance,
                None => i32::from(self.file.device_advance(self.face, glyph, self.size.wide).ok_or(SystemError::Undrawable)?),
            },
            Err(error @ StrikeError::Unreadable) => return Err(SystemError::Strike(error)),
        };
        self.emboldened(advance).ok_or(SystemError::Unsized)
    }

    /// 文字 `code` (Unicode の符号位置) のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`
    /// - 後: cmap のグリフの番号 @test(the_pgothic_advances_follow_hmtx)
    pub(super) fn glyph(&self, code: u32) -> Result<u16, SystemError> {
        glyph_of(self.face, code).ok_or(SystemError::MissingGlyph)
    }

    /// 画素の数の送り幅 `width` を、太字の合成なら 1 画素広げた送り幅。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 太字の合成でも、画素の数が 0 の送り幅は 0 のまま @test(sake::guests uspkeep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, i32) -> Option<i32>)]
    fn emboldened(&self, width: i32) -> Option<i32> {
        width.checked_add(i32::from(self.bold && width != 0))
    }

    /// em の単位の幅 `units` の画素の数。等幅の面の、平均の幅の 2 倍の幅 (全角) は、`doubled` なら平均の幅の画素の数の 2 倍。太字の合成は [`Sized::emboldened`]。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`、`doubled` で幅が変わるのに `doubled` が無ければ `Unmeasured`
    /// - 後: 等幅の面の全角で `doubled` が真なら平均の幅の [`scaled`] の 2 倍、他は [`scaled`] の値に、[`Sized::emboldened`] の太字の分を足したもの @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests glyphwidths::the_default_host_matches_windows)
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
        self.emboldened(width).ok_or(SystemError::Unsized)
    }

    /// 行の基線から上と下の画素の数 (tmAscent と tmDescent)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`
    /// - 後: MS Shell Dlg 2 は [`ShellFont`] の値、VDMX にその大きさのある面はその値 ([`FontFile::device_rows`])、他は usWinAscent と usWinDescent の [`scaled`] @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests msgbox::the_default_host_matches_windows)
    fn rows(&self) -> Result<(i32, i32), SystemError> {
        if let Some(shell) = self.shell {
            return Ok((shell.ascent, shell.descent));
        }
        if let Some((above, below)) = self.file.device_rows(self.face, self.size.tall) {
            return Ok((i32::from(above), i32::from(below)));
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
    fn units(&self, glyph: u16) -> Result<u16, SystemError> {
        self.face.advances.get(usize::from(glyph)).or(self.face.advances.last()).copied().ok_or(SystemError::NoFace)
    }
}

/// 文字 `code` が CP932 で 2 バイトの字か。CP932 に無い字は `None`。
///
/// # 契約
/// - 拒む: CP932 に無い字なら `None`
/// - 後: [`encode`] の似た字に置き換えない答えが 2 バイトか @test(the_full_width_letters_depend_on_the_code_page)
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
pub(super) fn hinted(ppem: u32, linear: u8) -> bool {
    ppem < u32::from(linear)
}

/// 面 `face` の文字 `code` のグリフの番号 (対応の並びは符号位置の順なので、半分ずつ狭めて探す)。
///
/// # 契約
/// - 拒む: 文字が面の対応に無ければ `None`
/// - 後: 対応の並びのその文字のグリフ @test(the_binary_search_finds_what_a_scan_finds)
#[must_use]
pub fn glyph_of(face: &Face, code: u32) -> Option<u16> {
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
pub(super) const fn draws_strike(quality: u8, gray: Option<bool>) -> bool {
    match quality {
        0..=3 | 5 | 6 => true,
        4 => matches!(gray, Some(false)),
        7..=u8::MAX => false,
    }
}

/// 文字の列 `letters` を描く並び: tmAscent・行の高さと、文字ごとの送り幅と画素。
///
/// Windows (guest/textstrike.golden): 面に埋め込みのビットマップがある大きさは、ビットマップの点をそのまま白黒で描き、送り幅は
/// ビットマップの寸法でなく hmtx の [`scaled`]。`paletted` は描く先が 8 ビットの画素かで、他の大きさはそこへ [`bilevel::line`] で描く。
///
/// # 契約
/// - 拒む: [`sized`]・[`metrics`] の拒むもの、文字があれば、[`Sized::lettered`]・[`bilevel::line`] の拒むもの、埋め込みのビットマップの大きさで [`draws_strike`] の描かない品質なら `Unmeasured`、ビットマップを引けない文字は `Strike`、他の大きさで ClearType でない品質か、命令を使う大きさか、横と縦の違う大きさか、測った上限を超える大きさなら `Unmeasured`、輪郭を描けなければ `Undrawable`
/// - 後: 文字の順の送り幅と、埋め込みのビットマップ (太字は [`Dots::struck_twice`]) か [`cleartype::image`] の像か [`bilevel::line`] の画素 (文字が無ければどの品質でも画素も無い @test(sake::guests textkeep::the_default_host_matches_windows))。基線から上 tmAscent・下 tmDescent の行だけを描く @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::wizard wizpaint_matches_japanese_windows)
pub(super) fn line(files: &[FontFile], face: SystemFace, logical: &Font, letters: &[Letter], paletted: bool) -> Result<Line, SystemError> {
    let found = sized(files, face, logical)?;
    let ppem = found.size.square().ok_or(SystemError::Unmeasured)?;
    let metrics = metrics(files, face, logical)?;
    if letters.is_empty() {
        return Ok(Line { ascent: metrics.ascent, height: metrics.height, steps: Vec::new(), letters: Letters::Images(Vec::new()) });
    }
    if paletted && !found.face.has_strike(ppem) {
        return bilevel::line(files, face, logical, letters);
    }
    if found.face.has_strike(ppem) {
        if !draws_strike(logical.quality(), found.face.grays(ppem)) {
            return Err(SystemError::Unmeasured);
        }
        let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index)).ok_or(SystemError::Strike(StrikeError::NoStrike))?;
        let (mut steps, mut dots) = (Vec::with_capacity(letters.len()), Vec::with_capacity(letters.len()));
        for &letter in letters {
            let (glyph, step) = found.lettered(letter)?;
            let plain = strikes.dots(ppem, glyph).map_err(SystemError::Strike)?;
            steps.push(step);
            dots.push(if found.bold { plain.struck_twice().ok_or(SystemError::Unsized)? } else { plain });
        }
        return Ok(Line { ascent: metrics.ascent, height: metrics.height, steps, letters: Letters::Dots(dots) });
    }
    let largest = if found.bold { LARGEST_BOLD } else { LARGEST };
    if !CLEARTYPE_QUALITIES.contains(&logical.quality()) || ppem > largest {
        return Err(SystemError::Unmeasured);
    }
    let (mut steps, mut images) = (Vec::with_capacity(letters.len()), Vec::with_capacity(letters.len()));
    for &letter in letters {
        let (glyph, step) = found.lettered(letter)?;
        let plain = found.face.draws_plain_outlines(ppem);
        let fitted = !plain && fitted::is_measured(&fitted::Drawn { face: found.face, ppem, quality: logical.quality(), bold: found.bold, glyph });
        let image = if fitted {
            let hinted = found.file.cleartype_hinted(found.face, glyph, found.size).ok_or(SystemError::Undrawable)?;
            sake_font::cleartype::fitted_image(&hinted.contours, hinted.dropout).ok_or(SystemError::Undrawable)?
        } else {
            // 命令を使う大きさの、測っていない字は Windows の画素を作れないので断る。例外は MessageBox の書体の、命令を実行できない字だけ ([`Glyphs::MessageBox`])。
            if !plain && (logical.glyphs != Glyphs::MessageBox || found.file.hinted(found.face, glyph, found.size).is_some()) {
                return Err(SystemError::Unmeasured);
            }
            let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
            let dropout = |size| found.face.dropout(size).or((!plain).then_some(Dropout::Off));
            cleartype::image(&contours, found.face.upm, dropout, ppem, found.bold).ok_or(SystemError::Undrawable)?
        };
        steps.push(step);
        images.push(image);
    }
    Ok(Line { ascent: metrics.ascent, height: metrics.height, steps, letters: Letters::Images(images) })
}

/// 描く文字の並び ([`line`] の濃さの像か、[`bilevel::line`] の画素)。
pub(super) struct Line {
    /// tmAscent。
    pub(super) ascent: i32,
    /// tmHeight。
    pub(super) height: i32,
    /// 文字ごとの送り幅。
    pub(super) steps: Vec<i32>,
    /// 文字ごとの画素。
    pub(super) letters: Letters,
}

/// 並べる文字ごとの画素。
pub(super) enum Letters {
    /// 埋め込みのビットマップの点 (白黒)。
    Dots(Vec<Dots>),
    /// ClearType の濃さの像。
    Images(Vec<Image>),
    /// 平滑化しない輪郭の灯す画素の (列, 行)。行は基線のすぐ下が 0 ([`bilevel::line`])。
    Lit(Vec<Vec<(i64, i64)>>),
}

/// 論理フォント `logical` で、1252 の 0x80 以上のバイト `byte` の文字の符号位置。測っていなければ `None`。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの
/// - 後: 1252 の面の [`fitted::western_code`]、他は `None` @test(sake::guests shellwest::the_default_host_matches_windows)
pub(super) fn western_code(files: &[FontFile], face: SystemFace, logical: &Font, byte: u8) -> Result<Option<u32>, SystemError> {
    if face.code_page != CodePage::Western {
        return Ok(None);
    }
    let found = sized(files, face, logical)?;
    Ok(found.size.square().and_then(|ppem| fitted::western_code(found.face, ppem, found.bold, byte)))
}

/// tmHeight (ダイアログの基準の単位の高さ)。
///
/// # 契約
/// - 拒む: [`sized`]・[`Sized::rows`] の拒むもの、32 ビットに収まらなければ `Unsized`
/// - 後: 行の上と下の画素の数の和 @test(the_pgothic_dialog_font_has_measured_base_units)
pub(super) fn height(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<i32, SystemError> {
    sized(files, face, logical)?.height()
}

/// 面に無い文字 `code` を、つないだ別のフォントでなく、面の既定の文字のグリフ ([`Sized::undefined`]) で描くか。
///
/// Windows 実機 (808、guest/glyphchar.ja-golden): 制御文字と、932 の対応の無いバイトの私用領域の字 (U+F8F0 から U+F8F3) は既定の文字。
/// 0x02・0x0C・0x7F は、つないだ別のフォントの空白のグリフ。
///
/// # 契約
/// - 後: 上の範囲なら真 @kani(gdi_system_undrawn) @test(sake::guests glyphchar_matches_japanese_windows)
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
pub(super) const fn draws_own_glyph(face: &Face, code: u32, code_page: sake::run::CodePage) -> bool {
    match code_page {
        sake::run::CodePage::Japanese => code != LINKED_MIDDLE_DOT,
        sake::run::CodePage::Western => !(face.fixed_pitch && code == LINKED_MIDDLE_DOT),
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
pub(super) fn text_face(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<Vec<u8>, SystemError> {
    let found = face_of(files, face)?;
    let family = match (face.choice, face.code_page) {
        (Choice::Substituted | Choice::Shell, _) => return Ok(logical.name().to_vec()),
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
pub(super) const fn dialog_pitch(choice: Choice, code_page: CodePage, extended: bool, fixed: bool) -> u8 {
    match (choice, code_page) {
        (Choice::Named, CodePage::Japanese) if extended => if fixed { 0x31 } else { 0x32 },
        (Choice::Named | Choice::Substituted | Choice::Shell | Choice::Mapped, CodePage::Japanese | CodePage::Western) => 0,
    }
}

pub(super) mod bilevel;
mod fitted;
mod chars;
pub(super) mod japanese;
mod letter;
mod shell;

#[cfg(test)]
pub(super) mod tests;

#[cfg(kani)]
mod proofs;
