//! システムのフォント: 機械のフォントのファイル ([`sake::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字の合成の寸法と画素は CI の Windows (guest/textsys.golden) で測った。斜体の合成と、測っていない形の面は `SystemError` で断る。

use sake_num::{Absent, OrAbsent};
use crate::scaling::{Em, Glyph, Rows, Widths, WinLine, across, emboldened};
use sake_font::bytecode::Ppem;
pub use self::chars::{Chars, wide_chars};
pub use self::letter::Letter;
use self::shell::ShellFont;
use sake_font::cleartype::{self, Image};
use sake_font::cleartype::Dropout;
use crate::logfont::{Font, Glyphs};
use sake_font::strike::{Dots, StrikeError};
use sake_font::sysface::{Face, FontFile, Panose};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::codepage::cp932::{Encoded, encode, is_lead};
use sake_kernel32_core::codepage::{ansi, western_unit, wide};
use sake_kernel32_core::codepage::drawn_japanese;
use sake_kernel32_core::ctype::upper;

pub use crate::logfont::{Choice, SystemFace};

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

pub use crate::logfont::Asked;

/// 大文字の UTF-16 の名前 `want` と名前 1 の綴り (全ての言語) のどれかが LCMAP_UPPERCASE の写しで一致する、最初の面の添字 (ファイルと面)。
///
/// # 契約
/// - 拒む: 一致する面が無ければ `None`
/// - 後: ファイルの順・面の順で最初に一致する面 @test(faces_are_found_by_every_spelling_of_their_name)
#[must_use]
pub fn named(files: &[FontFile], want: &[u16]) -> Option<(usize, usize)> {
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
///   [`super::substitute::stand_in`] の面 @test(faces_are_found_by_every_spelling_of_their_name) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows) @test(sake::guests japan::facefall::the_japanese_host_matches_windows)
pub fn find(files: &[FontFile], face: &[u8], asked: Asked, code_page: CodePage) -> Option<SystemFace> {
    let name = face.split(|&byte| byte == 0).next().absent_default(Absent::Empty);
    let want: Vec<u16> = wide(name, code_page)?.into_iter().map(upper).collect();
    let style = styles::Style { weight: asked.weight, italic: asked.italic };
    if let Some(face) = held(files, &want, code_page) {
        return Some(styles::restyled(files, face, style));
    }
    match code_page {
        CodePage::Western => None,
        CodePage::Japanese => {
            if charset(asked.charset, code_page) != Some(SHIFTJIS_CHARSET) || super::substitute::installed(&want) {
                return None;
            }
            let (file, face) = named(files, &units(super::substitute::stand_in(asked.pitch_and_family)?.name()))?;
            Some(styles::restyled(files, SystemFace { file, face, code_page, choice: Choice::Mapped }, style))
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
#[must_use]
pub fn held(files: &[FontFile], want: &[u16], code_page: CodePage) -> Option<SystemFace> {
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
#[must_use]
pub const fn ppem(height: i32, line_is_em: bool) -> Option<u32> {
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
    /// tmExternalLeading ([`answers::external_leading`])。
    pub external: i32,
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
    /// tmItalic (斜体の面なら 0xFF)。
    pub italic: u8,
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
pub const SHIFTJIS_CHARSET: u8 = 0x80;

/// ダイアログのテンプレートの書体のフォントの lfCharSet: テンプレートの文字集合ではなく、既定の ANSI コードページ `code_page` で決まる。
///
/// # 契約
/// - 後: 932 は SHIFTJIS_CHARSET、1252 は ANSI_CHARSET @kani(gdi_dialog_charset) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub const fn dialog_charset(code_page: CodePage) -> u8 {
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
/// - 後: ANSI_CHARSET と SHIFTJIS_CHARSET はそのまま、DEFAULT_CHARSET は 932 なら SHIFTJIS_CHARSET、1252 なら ANSI_CHARSET @kani(gdi_system_charset) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows)
#[must_use]
pub const fn charset(asked: u8, code_page: CodePage) -> Option<u8> {
    match (asked, code_page) {
        (ANSI_CHARSET | SHIFTJIS_CHARSET, CodePage::Japanese | CodePage::Western) => Some(asked),
        (DEFAULT_CHARSET, CodePage::Japanese) => Some(SHIFTJIS_CHARSET),
        (DEFAULT_CHARSET, CodePage::Western) => Some(ANSI_CHARSET),
        _ => None,
    }
}

/// tmPitchAndFamily: PANOSE の (bFamilyType, bSerifStyle) と等幅か。
///
/// Windows 実機 (guest/sysfont.golden): 文字と表示 (2)・普通のゴシック (11) の面は、等幅なら FF_MODERN、
/// そうでなければ FF_SWISS に TMPF_FIXED_PITCH (可変の印) を付け、どちらも TMPF_VECTOR と TMPF_TRUETYPE を付ける。
/// 文字と表示 (2)・飾りの形の指定の無い (0) 等幅の面 (guest/fontfilew.ja-golden の kz) は FF_DONTCARE に TMPF_VECTOR と
/// TMPF_TRUETYPE。日本語版 Windows (コードページ 932、guest/outlinetm.ja-golden) では、可変の幅のゴシックの面も FF_MODERN。
///
/// # 契約
/// - 拒む: (2, 11) と等幅の (2, 0) と、1252 の可変の幅の (2, 2) の他は測っていないので `None`
/// - 後: (2, 11) は等幅なら 0x36、そうでなければ 932 で 0x37・1252 で 0x27。等幅の (2, 0) は 0x06、1252 の可変の幅の (2, 2) は 0x17 (Times New Roman、guest/timesmetrics.golden) @kani(gdi_system_pitch_and_family) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests japan::fontfilew::the_japanese_host_matches_windows) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
#[must_use]
pub const fn pitch_and_family(panose: Panose, fixed: bool, code_page: CodePage) -> Option<u8> {
    /// TMPF_FIXED_PITCH (立っていれば可変の幅)。
    const VARIABLE: u8 = 0x01;
    /// TMPF_VECTOR と TMPF_TRUETYPE。
    const OUTLINE: u8 = 0x02 | 0x04;
    /// FF_SWISS。
    const SWISS: u8 = 0x20;
    /// FF_MODERN。
    const MODERN: u8 = 0x30;
    /// FF_ROMAN。
    const ROMAN: u8 = 0x10;
    match (panose.family, panose.serif, fixed, code_page) {
        (2, 11, true, _) => Some(MODERN | OUTLINE),
        (2, 11, false, CodePage::Japanese) => Some(MODERN | OUTLINE | VARIABLE),
        (2, 11, false, CodePage::Western) => Some(SWISS | OUTLINE | VARIABLE),
        (2, 0, true, _) => Some(OUTLINE),
        (2, 2, false, CodePage::Western) => Some(ROMAN | OUTLINE | VARIABLE),
        _ => None,
    }
}

/// 面 `face`。
pub(crate) fn face_of(files: &[FontFile], face: SystemFace) -> Result<&Face, SystemError> {
    files.get(face.file).and_then(|file| file.faces.get(face.face)).ok_or(SystemError::NoFace)
}

pub use crate::smooth::CLEARTYPE_QUALITIES;

pub mod answers;
pub mod bilevel;
pub mod drawing;
mod sized;
mod spelled;
pub mod fitted;
mod chars;
pub mod japanese;
mod letter;
mod shell;
pub mod styles;

#[cfg(test)]
pub(crate) mod tests;

#[cfg(kani)]
mod proofs;

pub use self::answers::{DialogFace, draws_own_glyph, is_undefined, metrics, text_face, dialog_pitch};
pub use self::drawing::{Letters, Line, advance, draws_strike, height, hinted, line};
pub use self::sized::{Sized, Stepping, sized};
pub use self::spelled::Spelled;
#[cfg(any(test, kani))]
use self::sized::{double_byte, doubles};
