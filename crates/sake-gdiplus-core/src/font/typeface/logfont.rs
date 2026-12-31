//! フォントと LOGFONT の間の写し (GdipGetLogFontA・W と GdipCreateFontFromLogfontA・W)。

use sake_gdiplus_rules::page::logfont_height;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::codepage::{CodePage, wide};
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;
use sake_winapi::args::{GpFont, GpGraphics, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::path::encode_units;

use crate::cases::GdiplusCase;
use crate::font::machine::{Found, Machine, Selected};
use crate::font::typeface::calls::{State, font_for};
use crate::font::typeface::{BOLD, Font, ITALIC, STRIKEOUT, UNDERLINE};
use crate::objects::{Shelf, answer, give, give_nothing, held, refused, words};

#[cfg(test)]
mod tests;

/// 普通の太さ (FW_NORMAL)。
const NORMAL_WEIGHT: u32 = 400;
/// 太字の太さ (FW_BOLD)。
const BOLD_WEIGHT: u32 = 700;
/// 太字にする、普通の太さとの差。これより大きければ太字。
const BOLD_STEP: i32 = 150;
/// 名前の長さの最大 (NUL を除く)。
const LONGEST_FACE: usize = 31;
/// UnitWorld。
const WORLD: u32 = 0;

/// ゲストの LOGFONT の、書体を選ぶ値。
pub struct LogFont {
    /// lfHeight。
    height: u32,
    /// lfWeight。
    weight: u32,
    /// lfItalic・lfUnderline・lfStrikeOut・lfCharSet。
    marks: [u8; 4],
    /// lfFaceName (NUL の前まで)。
    face: Vec<u16>,
}

/// LOGFONT の名前の文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Letters {
    /// LOGFONTA: 既定のコードページのバイト。
    Narrow,
    /// LOGFONTW: UTF-16。
    Wide,
}

/// 名前を LOGFONT の欄の、NUL までのバイトにする関数 ([`write_wide`] と [`write_narrow`])。
type Write = fn(&[u16], CodePage) -> Option<Vec<u8>>;

impl LogFont {
    /// LOGFONT の初めの七語 `fields` と名前 `face` の値。
    ///
    /// # 契約
    /// - 後: 幅と二つの角度と、終わりの四つのバイトは使わない。名前の初めの `@` は取る @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
    fn of([height, _, _, _, weight, marks, _]: [u32; 7], face: Vec<u16>) -> LogFont {
        let face = face.strip_prefix(&[u16::from(b'@')]).map(<[u16]>::to_vec).absent(Absent::NotFound, face.clone());
        LogFont { height, weight, marks: marks.to_le_bytes(), face }
    }

    /// 選ぶ族の番号と、太字と斜体の書式。
    ///
    /// # 契約
    /// - 後: 測っていない名前・文字集合・太さなら `Unmeasured`、GDI+ で使えない書体を選ぶなら `Refused`。全ての太さを測った族は太さが [`is_bold`] なら太字、他は測った書式 @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back) @test(sake::guests gdiplist::the_default_host_matches_windows)
    fn chosen(&self, machine: &Machine) -> Selected<(usize, u32)> {
        let [italic, _, _, charset] = self.marks;
        let slanted = italic != 0;
        if let Found::Family(index) = machine.find(&self.face)
            && machine.families.get(index).is_some_and(|listed| listed.whole)
        {
            if matches!(machine.drawn(&self.face, charset, (NORMAL_WEIGHT, false)), Selected::Unmeasured) {
                return Selected::Unmeasured;
            }
            let bold = if is_bold(self.weight) { BOLD } else { 0 };
            return Selected::Of((index, bold | if slanted { ITALIC } else { 0 }));
        }
        match machine.drawn(&self.face, charset, (self.weight, slanted)) {
            Selected::Of(drawn) => Selected::Of((drawn.family, drawn.style)),
            Selected::Refused => Selected::Refused,
            Selected::Unmeasured => Selected::Unmeasured,
        }
    }
}

/// lfWeight `weight` は太字か。
///
/// # 契約
/// - 後: 32 ビットで 400 を引いた符号つきの差が 150 より大きければ真 @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back) @kani(gdiplus_logfont_weights)
pub(super) const fn is_bold(weight: u32) -> bool {
    weight.wrapping_sub(NORMAL_WEIGHT).cast_signed() > BOLD_STEP
}

/// lfHeight `height` の em。`default_em` は、全ての高さを測った族なら lfHeight が 0 のときの em。
///
/// # 契約
/// - 後: 全ての高さを測った族は行の高さが em と同じなので、高さの大きさがそのまま em (0 は `default_em`、1 と 2 は 2)。32768 と 65536 以上は作れない。
///   他の族は -3 から -32767 だけ @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back) @test(sake::guests gdiplist::the_default_host_matches_windows) @kani(gdiplus_logfont_heights)
pub(super) const fn em_of(height: u32, default_em: Option<u32>) -> Selected<u32> {
    let signed = height.cast_signed();
    match (signed.unsigned_abs(), default_em) {
        (size @ 3..=0x7fff, None) if signed < 0 => Selected::Of(size),
        (_, None) => Selected::Unmeasured,
        (0, Some(em)) => Selected::Of(em),
        (1 | 2, Some(_)) => Selected::Of(2),
        (0x8000 | 0x1_0000.., Some(_)) => Selected::Refused,
        (size, Some(_)) => Selected::Of(size),
    }
}

/// LOGFONT `log` の初めの七語と、残りの名前の欄のバイトを読む。`N` は構造体の語の数。
fn read_fields<const N: usize>(guest: &mut Guest<'_>, log: Va) -> Result<([u32; 7], Vec<u8>), Halt> {
    let row = words::<N>(guest, log)?;
    let mut fields = [0; 7];
    for (field, word) in fields.iter_mut().zip(row) {
        *field = word;
    }
    let mut name = Vec::new();
    for word in row.iter().skip(fields.len()) {
        name.extend(word.to_le_bytes());
    }
    Ok((fields, name))
}

/// LOGFONTW `log` を読む。
fn read_wide_log(guest: &mut Guest<'_>, log: Va) -> Result<LogFont, Halt> {
    let (fields, name) = read_fields::<23>(guest, log)?;
    let units = name.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair));
    Ok(LogFont::of(fields, units.take_while(|unit| *unit != 0).collect()))
}

/// LOGFONTA `log` を読む。名前が既定のコードページのバイトでなければ `UnmeasuredFaceName`。
fn read_narrow_log(guest: &mut Guest<'_>, log: Va, code_page: CodePage) -> Result<LogFont, Halt> {
    let (fields, mut name) = read_fields::<15>(guest, log)?;
    let length = name.iter().position(|byte| *byte == 0).absent(Absent::NotFound, name.len());
    name.truncate(length);
    let Some(face) = wide(&name, code_page) else { return Err(Halt::Refused(GdiplusCase::UnmeasuredFaceName.into())) };
    Ok(LogFont::of(fields, face))
}

/// NULL を書いて NotTrueTypeFont。`error` があれば最後のエラーをその値にする。
fn not_true_type(guest: &mut Guest<'_>, out: Va, error: Option<WinError>) -> Result<Answer, Halt> {
    let mut answered = give_nothing(guest, Status::NotTrueTypeFont, out)?;
    answered.error = error;
    Ok(answered)
}

/// `GdipCreateFontFromLogfontA`・`W` の共通: `letters` の LOGFONT を `dc` で選んだ書体のフォントを作る。
fn create(mut state: State<'_>, (dc, log, out): (Hdc, Va, Va), letters: Letters) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    if dc.0 == 0 || log.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    match state.dcs.is_dc(dc.0) {
        Some(true) => {}
        Some(false) => return Err(Halt::Refused(GdiplusCase::UnmeasuredLogFontDc.into())),
        None => return not_true_type(&mut state.guest, out, Some(WinError::INVALID_HANDLE)),
    }
    let log = match letters {
        Letters::Narrow => read_narrow_log(&mut state.guest, log, state.tables.code_page)?,
        Letters::Wide => read_wide_log(&mut state.guest, log)?,
    };
    let (_, error) = state.tables.installed_collection()?;
    let machine = state.tables.machine();
    let unmeasured = Halt::Refused(GdiplusCase::UnmeasuredLogFont.into());
    let (index, shape) = match log.chosen(machine) {
        Selected::Of(chosen) => chosen,
        Selected::Refused => return not_true_type(&mut state.guest, out, error),
        Selected::Unmeasured => return Err(unmeasured),
    };
    let default_em = machine.families.get(index).filter(|listed| listed.whole).map(|_| machine.default_em);
    let em = match em_of(log.height, default_em) {
        Selected::Of(em) => em,
        Selected::Refused => return not_true_type(&mut state.guest, out, error),
        Selected::Unmeasured => return Err(unmeasured),
    };
    let [_, underline, strikeout, _] = log.marks;
    let lines = if underline == 0 { 0 } else { UNDERLINE } | if strikeout == 0 { 0 } else { STRIKEOUT };
    let family = state.tables.machine_family(index)?;
    let font = Font { family, size: Real::from_int(em.cast_signed()), style: shape | lines, unit: WORLD };
    let mut given = give(Shelf { made: state.tables.made, table: state.fonts }, &mut state.guest, font, out)?;
    given.error = error;
    Ok(given)
}

/// `GdipCreateFontFromLogfontA(DC, LOGFONTA, 出力先)`。
///
/// # 契約
/// - 拒む: DC でない GDI の物なら `UnmeasuredLogFontDc`、測っていない LOGFONT なら `UnmeasuredLogFont` か `UnmeasuredFaceName`、触れられなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、DC か LOGFONT か出力先が NULL なら InvalidParameter で出力先に触れない。GDI に無い DC は最後のエラーを
///   ERROR_INVALID_HANDLE にし、使えない書体と同じく NULL を書いて NotTrueTypeFont。他は、単位が UnitWorld で大きさが選んだ em のフォントのポインタを
///   書いて Ok @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
pub fn create_font_narrow(state: State<'_>, args: (Hdc, Va, Va)) -> Result<Answer, Halt> {
    create(state, args, Letters::Narrow)
}

/// `GdipCreateFontFromLogfontW(DC, LOGFONTW, 出力先)`。
///
/// # 契約
/// - 拒む: [`create_font_narrow`] の拒むもの
/// - 後: LOGFONTW についての [`create_font_narrow`] の答え @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
pub fn create_font_wide(state: State<'_>, args: (Hdc, Va, Va)) -> Result<Answer, Halt> {
    create(state, args, Letters::Wide)
}

/// 書式 `style` に書式 `bit` があれば 1、無ければ 0。
const fn flag(style: u32, bit: u32) -> u8 {
    if style & bit == 0 { 0 } else { 1 }
}

/// フォント `font` を描く先 `graphics` で描く LOGFONT を、名前を `write` にして `out` へ書く。
fn tell_logfont(mut state: State<'_>, (font, graphics, out): (GpFont, GpGraphics, Va), write: Write) -> Result<Answer, Halt> {
    let font = match font_for(state.fonts, font.0, out)? {
        Ok(font) => font,
        Err(status) => return Ok(answer(status)),
    };
    let graphics = match held(state.graphics, graphics.0)? {
        Ok(graphics) => graphics,
        Err(status) => return Ok(answer(status)),
    };
    let family = match held(state.tables.families, font.family)? {
        Ok(family) => family,
        Err(status) => return Ok(answer(status)),
    };
    if !graphics.converts(font.unit) {
        return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
    }
    let em = font.length().em(graphics.page.dots());
    let (face, charset) = family.face();
    let Some(face) = write(face, state.tables.code_page) else { return Err(Halt::Refused(GdiplusCase::UnmeasuredFaceName.into())) };
    let weight = if font.style & BOLD == 0 { NORMAL_WEIGHT } else { BOLD_WEIGHT };
    let marks = [flag(font.style, ITALIC), flag(font.style, UNDERLINE), flag(font.style, STRIKEOUT), charset];
    let head = [logfont_height(em), 0, 0, 0, weight, u32::from_le_bytes(marks), 0];
    let mut bytes = Vec::new();
    for word in head {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(face);
    state.guest.write(out, &bytes)?;
    Ok(answer(Status::Ok))
}

/// `GdipGetLogFontA(フォント, 描く先, LOGFONTA の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けない名前なら `UnmeasuredFaceName`
/// - 後: フォントか描く先か出力先が NULL なら InvalidParameter。他は高さが em の画素の数の負の数、幅と角度が 0、太さが 400 か 700 の LOGFONT を、
///   名前の NUL まで書いて Ok (その後には触れない) @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
pub fn get_log_font_narrow(state: State<'_>, args: (GpFont, GpGraphics, Va)) -> Result<Answer, Halt> {
    tell_logfont(state, args, write_narrow)
}

/// `GdipGetLogFontW(フォント, 描く先, LOGFONTW の出力先)`。
///
/// # 契約
/// - 拒む: [`get_log_font_narrow`] の拒むもの
/// - 後: LOGFONTW についての [`get_log_font_narrow`] の答え @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
pub fn get_log_font_wide(state: State<'_>, args: (GpFont, GpGraphics, Va)) -> Result<Answer, Halt> {
    tell_logfont(state, args, write_wide)
}

/// 名前 `face` を LOGFONTW の欄にする。31 単位より長ければ `None`。
fn write_wide(face: &[u16], _code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for unit in face {
        bytes.extend(unit.to_le_bytes());
    }
    bytes.extend([0; 2]);
    if face.len() <= LONGEST_FACE { Some(bytes) } else { None }
}

/// 名前 `face` を LOGFONTA の欄にする。コードページに無い字があるか、31 バイトより長ければ `None`。
fn write_narrow(face: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = encode_units(face, code_page).ok()?;
    if bytes.len() > LONGEST_FACE {
        return None;
    }
    bytes.push(0);
    Some(bytes)
}
