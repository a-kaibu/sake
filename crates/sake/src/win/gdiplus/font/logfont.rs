//! フォントと LOGFONT の間の写し (GdipGetLogFontA・W と GdipCreateFontFromLogfontA・W)。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::font::Font;
use crate::win::gdiplus::font::family::{Family, installed_collection, machine_family, machine_of};
use crate::win::gdiplus::font::machine::{Found, Machine, Selected};
use crate::win::gdiplus::graphics::Graphics;
use crate::win::gdiplus::graphics::page::DOTS;
use crate::win::gdiplus::needs;
use crate::win::gdiplus::objects;
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::path::encode_units;

/// 太字 (FontStyleBold)。
const BOLD: u32 = 1;
/// 斜体 (FontStyleItalic)。
const ITALIC: u32 = 2;
/// 下線 (FontStyleUnderline)。
const UNDERLINE: u32 = 4;
/// 取り消し線 (FontStyleStrikeout)。
const STRIKEOUT: u32 = 8;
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
pub(super) struct LogFont {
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
pub(super) enum Letters {
    /// LOGFONTA: 既定のコードページのバイト。
    Narrow,
    /// LOGFONTW: UTF-16。
    Wide,
}

/// 名前を LOGFONT の欄の、NUL までのバイトにする関数 ([`write_wide`] と [`write_narrow`])。
type Write = fn(&[u16], CodePage) -> Option<Vec<u8>>;

/// LOGFONT `log` の全ての `N` 語を読む。
///
/// # 契約
/// - 拒む: [`objects::read_rows`] の拒むもの
/// - 後: 初めの七語と、残りの名前の欄のバイト。触れられなければ access violation の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Va) -> Result<Result<([u32; 7], Vec<u8>), Reply>, End>)]
fn read_fields<const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, log: Va) -> Result<Result<([u32; 7], Vec<u8>), Reply>, End> {
    let rows = match objects::read_rows::<N>(ctx, api, (log, 1))? {
        Ok(rows) => rows,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut fields = [0; 7];
    let mut name = Vec::new();
    for row in &rows {
        for (field, word) in fields.iter_mut().zip(row) {
            *field = *word;
        }
        for word in row.iter().skip(fields.len()) {
            name.extend(word.to_le_bytes());
        }
    }
    Ok(Ok((fields, name)))
}

/// LOGFONTW `log` を読む。
///
/// # 契約
/// - 拒む: [`read_fields`] の拒むもの
/// - 後: 書体を選ぶ値。触れられなければ access violation の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Va) -> Result<Result<LogFont, Reply>, End>)]
fn read_wide_log(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, log: Va) -> Result<Result<LogFont, Reply>, End> {
    let read = read_fields::<23>(ctx, api, log)?;
    Ok(read.map(|(fields, name)| {
        let units = name.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair));
        LogFont::of(fields, units.take_while(|unit| *unit != 0).collect())
    }))
}

/// LOGFONTA `log` を読む。
///
/// # 契約
/// - 拒む: [`read_fields`] の拒むもの、名前が既定のコードページのバイトでなければ `UnmeasuredFaceName` の `End`
/// - 後: 書体を選ぶ値。触れられなければ access violation の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Va) -> Result<Result<LogFont, Reply>, End>)]
fn read_narrow_log(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, log: Va) -> Result<Result<LogFont, Reply>, End> {
    let (fields, mut name) = match read_fields::<15>(ctx, api, log)? {
        Ok(read) => read,
        Err(reply) => return Ok(Err(reply)),
    };
    let length = name.iter().position(|byte| *byte == 0).unwrap_or(name.len());
    name.truncate(length);
    let face = wide(&name, ctx.core().code_page).ok_or(unsupported(api, GdiplusCase::UnmeasuredFaceName))?;
    Ok(Ok(LogFont::of(fields, face)))
}

impl LogFont {
    /// LOGFONT の初めの七語 `fields` と名前 `face` の値。
    ///
    /// # 契約
    /// - 後: 幅と二つの角度と、終わりの四つのバイトは使わない。名前の初めの `@` は取る @test(sake::guests gdipfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: LOGFONT の値はどの値でも
    #[flux_rs::spec(fn([u32; 7], Vec<u16>) -> LogFont)]
    fn of([height, _, _, _, weight, marks, _]: [u32; 7], face: Vec<u16>) -> LogFont {
        let face = face.strip_prefix(&[u16::from(b'@')]).map_or(face.clone(), <[u16]>::to_vec);
        LogFont { height, weight, marks: marks.to_le_bytes(), face }
    }

    /// 選ぶ族の番号と、太字と斜体の書式。
    ///
    /// # 契約
    /// - 後: 測っていない名前・文字集合・太さなら `Unmeasured`、GDI+ で使えない書体を選ぶなら `Refused`。全ての太さを測った族は太さが [`is_bold`] なら太字、他は測った書式 @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 表の番号を返す
    #[flux_rs::spec(fn(&Self, &Machine) -> Selected<(usize, u32)>)]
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
/// - 後: 32 ビットで 400 を引いた符号つきの差が 150 より大きければ真 @test(sake::guests gdipfont::the_default_host_matches_windows) @kani(gdiplus_logfont_weights)
///
/// 篩型で絞らない: 太さはゲストの値でどの値でも
#[flux_rs::spec(fn(u32) -> bool)]
const fn is_bold(weight: u32) -> bool {
    weight.wrapping_sub(NORMAL_WEIGHT).cast_signed() > BOLD_STEP
}

/// lfHeight `height` の em。`default_em` は、全ての高さを測った族なら lfHeight が 0 のときの em。
///
/// # 契約
/// - 後: 全ての高さを測った族は行の高さが em と同じなので、高さの大きさがそのまま em (0 は `default_em`、1 と 2 は 2)。32768 と 65536 以上は作れない。
///   他の族は -3 から -32767 だけ @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows) @kani(gdiplus_logfont_heights)
///
/// 篩型で絞らない: 高さはゲストの値でどの値でも
#[flux_rs::spec(fn(u32, Option<u32>) -> Selected<u32>)]
const fn em_of(height: u32, default_em: Option<u32>) -> Selected<u32> {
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

/// `GdipCreateFontFromLogfontA`・`W` の共通: `letters` の LOGFONT を `dc` で選んだ書体のフォントを作る。
///
/// # 契約
/// - 拒む: DC でない GDI の物なら `UnmeasuredLogFontDc`、測っていない LOGFONT なら `UnmeasuredLogFont`、[`installed_collection`] と [`read_narrow_log`] と [`read_wide_log`] の拒むものなら `End`
/// - 後: 起きていなければ GdiplusNotInitialized、DC か LOGFONT か出力先が NULL なら InvalidParameter で出力先に触れない。GDI に無い DC は最後のエラーを ERROR_INVALID_HANDLE にし、使えない書体と同じく NULL を書いて NotTrueTypeFont。
///   他は、単位が UnitWorld で大きさが選んだ em のフォントのポインタを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 族のポインタを作った後か、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, Va), Letters) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (dc, log, out): (u32, Va, Va), letters: Letters) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if dc == 0 || log.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match needs::is_dc(ctx, dc) {
        Some(true) => {}
        Some(false) => return Err(unsupported(api, GdiplusCase::UnmeasuredLogFontDc)),
        None => {
            ctx.set_last_error(WinError::INVALID_HANDLE)?;
            return objects::give_nothing(ctx, Status::NotTrueTypeFont, out);
        }
    }
    let read = match letters {
        Letters::Narrow => read_narrow_log(ctx, api, log)?,
        Letters::Wide => read_wide_log(ctx, api, log)?,
    };
    let log = match read {
        Ok(log) => log,
        Err(reply) => return Ok(reply),
    };
    installed_collection(ctx, api)?;
    let machine = machine_of(ctx);
    let unmeasured = unsupported(api, GdiplusCase::UnmeasuredLogFont);
    let (index, shape) = match log.chosen(machine) {
        Selected::Of(chosen) => chosen,
        Selected::Refused => return objects::give_nothing(ctx, Status::NotTrueTypeFont, out),
        Selected::Unmeasured => return Err(unmeasured),
    };
    let default_em = machine.families.get(index).filter(|listed| listed.whole).map(|_| machine.default_em);
    let em = match em_of(log.height, default_em) {
        Selected::Of(em) => em,
        Selected::Refused => return objects::give_nothing(ctx, Status::NotTrueTypeFont, out),
        Selected::Unmeasured => return Err(unmeasured),
    };
    let [_, underline, strikeout, _] = log.marks;
    let lines = if underline == 0 { 0 } else { UNDERLINE } | if strikeout == 0 { 0 } else { STRIKEOUT };
    let family = machine_family(ctx, api, index)?;
    let font = Font { family, size: Real::from_int(em.cast_signed()), style: shape | lines, unit: WORLD };
    objects::give_object(ctx, api, font, out)
}

/// 書式 `style` に書式 `bit` があれば 1、無ければ 0。
///
/// # 契約
/// - 後: `bit` のビットがあれば 1、無ければ 0 @test(sake::guests gdipfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 書式はどの値でも
#[flux_rs::spec(fn(u32, u32) -> u8)]
const fn mark(style: u32, bit: u32) -> u8 {
    if style & bit == 0 { 0 } else { 1 }
}

/// `GdipGetLogFontA`・`W` の共通: フォント `font` を描く先 `graphics` で描く LOGFONT を、名前を `write` にして `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、`write` が拒む名前なら `UnmeasuredFaceName` の `End`
/// - 後: フォントか描く先か出力先が NULL なら InvalidParameter。他は高さが em の画素の数の負の数、幅と角度が 0、太さが 400 か 700 の LOGFONT を、名前の NUL まで書いて Ok (その後には触れない)。
///   World と Pixel の大きさは描く先の単位と倍率、他はその単位の画素の数で画素にする @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32, Va), Write) -> Result<Reply, End>)]
pub(super) fn tell_logfont(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (font, graphics, out): (u32, u32, Va), write: Write) -> Result<Reply, End> {
    let font = match objects::held_for_output::<Font>(ctx, api, font, out)? {
        Ok(font) => font,
        Err(status) => return Ok(status.reply()),
    };
    let graphics = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(graphics) => graphics,
        Err(status) => return Ok(status.reply()),
    };
    let Ok(family) = objects::held_object::<Family>(ctx, api, font.family)? else { return Ok(Status::InvalidParameter.reply()) };
    let em = font.per_inch().map_or(font.size * graphics.page.dots(), |per_inch| font.size * DOTS / per_inch);
    let (face, charset) = family.face();
    let face = write(face, ctx.core().code_page).ok_or(unsupported(api, GdiplusCase::UnmeasuredFaceName))?;
    let weight = if font.style & BOLD == 0 { NORMAL_WEIGHT } else { BOLD_WEIGHT };
    let marks = [mark(font.style, ITALIC), mark(font.style, UNDERLINE), mark(font.style, STRIKEOUT), charset];
    let mut bytes = le_bytes(&[em.to_int().wrapping_neg(), 0, 0, 0, weight, u32::from_le_bytes(marks), 0]);
    bytes.extend(face);
    Ok(ctx.write_or_raise(out, &bytes)?.err().unwrap_or(Status::Ok.reply()))
}

/// 名前 `face` を LOGFONTW の欄にする。
///
/// # 契約
/// - 拒む: 31 単位より長ければ `None`
/// - 後: UTF-16 の単位と NUL のバイト @test(sake::guests gdipfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の並びでも
#[flux_rs::spec(fn(&[u16], CodePage) -> Option<Vec<u8>>)]
pub(super) fn write_wide(face: &[u16], _code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = le_bytes(face);
    bytes.extend([0; 2]);
    if face.len() <= LONGEST_FACE { Some(bytes) } else { None }
}

/// 名前 `face` を LOGFONTA の欄にする。
///
/// # 契約
/// - 拒む: コードページ `code_page` に無い字があるか、31 バイトより長ければ `None`
/// - 後: コードページのバイトと NUL @test(sake::guests gdipfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の並びでも
#[flux_rs::spec(fn(&[u16], CodePage) -> Option<Vec<u8>>)]
pub(super) fn write_narrow(face: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = encode_units(face, code_page).ok()?;
    if bytes.len() > LONGEST_FACE {
        return None;
    }
    bytes.push(0);
    Some(bytes)
}
