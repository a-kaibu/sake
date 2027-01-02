//! 寸法を答える関数。

use super::*;

/// 面に無い文字 `code` を、つないだ別のフォントでなく、面の既定の文字のグリフ ([`Sized::undefined`]) で描くか。
///
/// Windows 実機 (808、guest/glyphchar.ja-golden): 制御文字と、932 の対応の無いバイトの私用領域の字 (U+F8F0 から U+F8F3) は既定の文字。
/// 0x02・0x0C・0x7F は、つないだ別のフォントの空白のグリフ。
///
/// # 契約
/// - 後: 上の範囲なら真 @kani(gdi_system_undrawn) @test(sake::guests japan::glyphchar::the_japanese_host_matches_windows)
#[must_use]
pub const fn is_undefined(code: u32) -> bool {
    matches!(code, 0x01 | 0x03..=0x0B | 0x0E..=0x1F | 0x80..=0x9F | 0xF8F0..=0xF8F3)
}

/// 文字 `code` の形を、Windows が面 `face` のファイルのグリフから描くか。
///
/// Windows 実機: 半角の中点 (U+FF65) だけは、面のグリフ (四角) でなく、つないだ別のフォントの点を描く。日本語版 (808、guest/glyphsweep.h と
/// guest/glyphchar.c の測り) ではどの面でも。既定の ANSI コードページが 1252 の Windows (guest/glyphhash.golden) では、可変の幅の面は自分のグリフを描く。
///
/// # 契約
/// - 後: U+FF65 で、等幅の面か既定の ANSI コードページ `code_page` が 932 なら偽 @test(the_linked_middle_dot_is_refused) @test(sake::guests glyphhash::the_default_host_matches_windows)
#[must_use]
pub const fn draws_own_glyph(face: &Face, code: u32, code_page: sake_kernel32_core::codepage::CodePage) -> bool {
    match code_page {
        sake_kernel32_core::codepage::CodePage::Japanese => code != LINKED_MIDDLE_DOT,
        sake_kernel32_core::codepage::CodePage::Western => !(face.fixed_pitch && code == LINKED_MIDDLE_DOT),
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
pub fn metrics(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<Metrics, SystemError> {
    let sized = sized(files, face, logical)?;
    let found = sized.face;
    if logical.is_decorated() {
        return Err(SystemError::Unmeasured);
    }
    let charset = charset(logical.charset(), face.code_page).ok_or(SystemError::Unmeasured)?;
    let units = |value: i32| u32::try_from(value).map_err(|_| SystemError::Unmeasured);
    let ppem = i32::try_from(sized.size.tall).map_err(|_| SystemError::Unsized)?;
    let rows = sized.rows()?;
    let Rows { ascent, descent } = rows;
    let height = rows.height().ok_or(SystemError::Unsized)?;
    if let Some(shell) = sized.shell {
        return Ok(Metrics {
            height,
            ascent,
            descent,
            internal: shell.internal,
            external: 0,
            average: shell.average,
            maximum: shell.maximum,
            weight: i32::from(if sized.bold { BOLD_WEIGHT } else { found.weight }),
            pitch_and_family: ShellFont::PITCH,
            charset,
            italic: 0,
            chars: Chars::Measured(ShellFont::CHARS),
        });
    }
    let average = sized.widened(units(i32::from(found.average_width))?, None)?;
    let maximum = sized.widened(units(found.box_width)?, None)?;
    Ok(Metrics {
        height,
        ascent,
        descent,
        internal: rows.leading(ppem).ok_or(SystemError::Unsized)?,
        external: external_leading(found, sized.size).ok_or(SystemError::Unsized)?,
        average,
        maximum,
        weight: i32::from(if sized.bold { BOLD_WEIGHT } else { found.weight }),
        pitch_and_family: pitch_and_family(found.panose, found.fixed_pitch, face.code_page).ok_or(SystemError::Unmeasured)?,
        charset,
        italic: if styles::italic(found) { 0xFF } else { 0 },
        chars: Chars::Range(found.char_range),
    })
}

/// tmExternalLeading: hhea の lineGap から、usWinAscent + usWinDescent が hhea の ascender - descender を超える分を引いた
/// em の単位の数を大きさ `size` に比べて丸めた画素の数。負なら 0。
///
/// Windows (guest/timesmetrics.golden の Times New Roman は lineGap 87・差 0 で 12 画素の em に 1)。
///
/// # 契約
/// - 拒む: `upm` が 0 か、32 ビットに収まらなければ `None`
/// - 後: 上の画素の数 @test(the_external_leading_is_the_rounded_rest_of_the_line_gap) @test(sake::guests timesmetrics::the_default_host_matches_windows)
#[must_use]
pub fn external_leading(face: &Face, size: Ppem) -> Option<i32> {
    let [ascender, descender, gap] = face.outline.mac.map(i64::from);
    let over = i64::from(face.win_line).checked_sub(ascender.checked_sub(descender)?)?;
    let units = gap.checked_sub(over)?.max(0);
    let upm = i64::from(face.upm);
    let twice = units.checked_mul(i64::from(size.tall))?.checked_mul(2)?.checked_add(upm)?;
    i32::try_from(twice.checked_div(upm.checked_mul(2)?)?).ok()
}

/// GetTextFaceA が書く、論理フォント `logical` で選んだ面の名前 (既定の ANSI コードページのバイト)。
///
/// Windows 実機 (guest/sysfont.golden の face、guest/fontw.ja-golden と guest/fontsubst.ja-golden): FontSubstitutes の別名は頼んだ綴りのまま、
/// 他は面の、機械の言語 (932 は日本語、1252 は英語) の名前 1。
///
/// # 契約
/// - 拒む: 面が無ければ `NoFace`、名前をコードページのバイトにできなければ `Unmeasured`
/// - 後: 上の名前 @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests japan::fontw::the_japanese_host_matches_windows) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows)
pub fn text_face(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<Vec<u8>, SystemError> {
    let found = face_of(files, face)?;
    let family = match (face.choice, face.code_page) {
        (Choice::Substituted | Choice::Shell, _) => return Ok(logical.name().to_vec()),
        (Choice::Named | Choice::Mapped, CodePage::Japanese) => &found.japanese,
        (Choice::Named | Choice::Mapped, CodePage::Western) => &found.english,
    };
    ansi(family, face.code_page).ok_or(SystemError::Unmeasured)
}

/// ダイアログのテンプレートと、選んだ面の形。
#[derive(Clone, Copy, Debug)]
pub struct DialogFace {
    /// DLGTEMPLATEEX か。
    pub extended: bool,
    /// 等幅の面か。
    pub fixed: bool,
}

/// ダイアログのテンプレートの書体の論理フォントの lfPitchAndFamily: 面の名前 `choice` で選んだ、等幅か (`fixed`) の面。
///
/// Windows 実機 (guest/dlgpitch.ja-golden の pitch、別名は guest/fontsubst.ja-golden の dialog.*): 932 の DLGTEMPLATEEX (`extended`) で
/// 面の名前そのもの (英語でも日本語でも) なら FF_MODERN (0x30) と FIXED_PITCH (1) か VARIABLE_PITCH (2)。古い DLGTEMPLATE と、
/// 別名 (MS Shell Dlg) なら 0。DS_SHELLFONT の有る無しでは変わらない。
///
/// # 契約
/// - 後: 上の値。1252 は 0 (Windows guest/dxmenuja.golden) @kani(gdi_dialog_pitch) @test(sake::guests japan::dlgpitch::the_japanese_host_matches_windows) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows)
#[must_use]
pub const fn dialog_pitch(choice: Choice, code_page: CodePage, DialogFace { extended, fixed }: DialogFace) -> u8 {
    match (choice, code_page) {
        (Choice::Named, CodePage::Japanese) if extended => if fixed { 0x31 } else { 0x32 },
        (Choice::Named | Choice::Substituted | Choice::Shell | Choice::Mapped, CodePage::Japanese | CodePage::Western) => 0,
    }
}
