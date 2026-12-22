//! GetOutlineTextMetricsA: 機械のフォントの OUTLINETEXTMETRICA (と、[`super::outline`] の返す OUTLINETEXTMETRICW の並び)。
//!
//! 日本語版 Windows 実機 (guest/outlinetm.ja-golden、msgothic.ttc の三つの面) で測った規則: 寸法の欄は表の値を
//! 大きさにして半分を 0 から遠い方へ丸めた画素 (負の半分は guest/widefont.ja-golden の 64 画素の外枠の左 -62.5 が -63)、otmsCapEmHeight は em の半分、otmsXHeight は em の四分の一。太字の合成は寸法を変えず、
//! fsSelection だけを BOLD にする。文字列は面の名前表の、既定のコードページの言語の (ファミリ・全体・形・識別) で、
//! 212 バイトの構造体の後ろに NUL で終わる ANSI のバイトで並ぶ。
//! - 出力先が NULL なら、大きさの引数に関わらず文字列までの大きさを返す。
//! - 大きさ 0 は 0、212 までは構造体の初めのその大きさ (otmSize もその大きさ、文字列の位置は 0) を書いてその大きさを返す。
//! - 大きさ 1 から 3 では otmSize が入らず、書いたバイトは OUTLINETEXTMETRICW の全体の大きさの下のバイト。
//! - 文字列までの大きさ以上なら全てを書く。

use super::cleartype::nearest;
use super::sysface::{Face, OutlineUnits};
use super::system::{self, SystemError, SystemFace};
use super::{sysfont_of, system_error, wire};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::text::font::Font;

/// アウトラインの寸法の関数。
pub static APIS: [Api; 1] = [api!(Gdi32, "GetOutlineTextMetricsA", get_outline_text_metrics_a)];

/// OUTLINETEXTMETRICA の、文字列の前の大きさ。
const FIXED_LEN: usize = 212;
/// OUTLINETEXTMETRICW の、文字列の前の大きさ。
const WIDE_FIXED_LEN: usize = 216;
/// 文字列の位置の 4 つの欄の始まり。
const OFFSETS_AT: usize = 196;
/// OS/2 の fsSelection の BOLD。
const SELECTION_BOLD: u16 = 0x20;
/// OS/2 の fsSelection の REGULAR。
const SELECTION_REGULAR: u16 = 0x40;
/// 文字列の並び: 名前の番号 1 (ファミリ)・4 (全体)・2 (形)・3 (識別)。
const NAME_ORDER: [u16; 4] = [1, 4, 2, 3];

/// em の単位の符号付きの値 `units` を em の画素の数 `ppem` の大きさの画素にする (半分は 0 から遠い方へ)。
///
/// # 契約
/// - 拒む: `upm` が 0 か、32 ビットに収まらなければ `None`
/// - 後: `units` × `ppem` / `upm` に最も近い整数 (半分は 0 から遠い方) @kani(gdi_outline_scaled) @test(sake::guests outlinetm_matches_japanese_windows) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 値はどの値でも (掛けて割るだけ、溢れは `None`)
#[flux_rs::spec(fn(i32, u32, u16) -> Option<i32>)]
fn scaled(units: i32, ppem: u32, upm: u16) -> Option<i32> {
    if upm == 0 {
        return None;
    }
    i32::try_from(nearest(i64::from(units).checked_mul(i64::from(ppem))?, i64::from(upm))).ok()
}

/// 既定のコードページの言語 (名前表の言語)。
///
/// # 契約
/// - 後: 932 は日本語 0x411、1252 は英語 0x409 @kani(gdi_outline_language)
///
/// 篩型で絞らない: 二つの値を写すだけ
#[flux_rs::spec(fn(CodePage) -> u16)]
const fn language(code_page: CodePage) -> u16 {
    match code_page {
        CodePage::Japanese => 0x411,
        CodePage::Western => 0x409,
    }
}

/// 面の文字列。
struct Strings {
    /// [`NAME_ORDER`] の順の、NUL で終わる ANSI のバイト。
    ansi: Vec<Vec<u8>>,
    /// OUTLINETEXTMETRICW の全体の大きさ (NUL で終わる UTF-16 の文字列まで)。
    wide_total: usize,
}

/// 面の名前表の、既定のコードページの言語の名前 `id` の UTF-16 の単位。
///
/// # 契約
/// - 拒む: その名前が無ければ `Unmeasured`
/// - 後: 名前表の順で初めの綴り @test(sake::guests outlinetm_matches_japanese_windows) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Face, u16, CodePage) -> Result<&[u16], SystemError>)]
fn named(face: &Face, id: u16, code_page: CodePage) -> Result<&[u16], SystemError> {
    let found = face.spellings.iter().find(|spelling| spelling.id == id && spelling.language == language(code_page));
    Ok(&found.ok_or(SystemError::Unmeasured)?.units)
}

/// 面の 4 つの文字列 ([`NAME_ORDER`] の順)。
///
/// # 契約
/// - 拒む: 既定のコードページの言語の名前が無いか、ANSI にできなければ `Unmeasured`、大きさが収まらなければ `Unsized`
/// - 後: 4 つの NUL で終わるバイトの列と、UTF-16 で並べた構造体の大きさ @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (変換するだけ)
#[flux_rs::spec(fn(&Face, CodePage) -> Result<Strings, SystemError>)]
fn strings(face: &Face, code_page: CodePage) -> Result<Strings, SystemError> {
    let mut found = Strings { ansi: Vec::new(), wide_total: WIDE_FIXED_LEN };
    for id in NAME_ORDER {
        let units = named(face, id, code_page)?;
        let mut bytes = crate::win::kernel32::codepage::ansi(units, code_page).ok_or(SystemError::Unmeasured)?;
        bytes.push(0);
        found.ansi.push(bytes);
        let wide = units.len().checked_add(1).and_then(|count| count.checked_mul(2)).ok_or(SystemError::Unsized)?;
        found.wide_total = found.wide_total.checked_add(wide).ok_or(SystemError::Unsized)?;
    }
    Ok(found)
}

/// 機械のフォントの OUTLINETEXTMETRIC。
struct Outline {
    /// OUTLINETEXTMETRICA の全体 (文字列まで)。
    ansi: Vec<u8>,
    /// その大きさ。
    total: u32,
    /// OUTLINETEXTMETRICW の全体の大きさ。
    wide_total: u32,
}

/// 構造体の後ろの寸法の欄 (otmMacAscent の前の fsSelection から otmsUnderscorePosition まで)。
///
/// # 契約
/// - 拒む: 傾いた面と、太さの印が REGULAR でない面は `Unmeasured`、32 ビットに収まらなければ `Unsized`
/// - 後: 124 バイトの DWORD の並び @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 表の値はどの値でも (大きさにして並べるだけ)
#[flux_rs::spec(fn(&Face, u32, bool) -> Result<Vec<u8>, SystemError>)]
fn dimensions(face: &Face, ppem: u32, bold: bool) -> Result<Vec<u8>, SystemError> {
    let OutlineUnits { panose: _, embedding, selection, slope, italic_angle, typo, bounds, mac, lowest_ppem, subscript, superscript, strikeout, underline } = face.outline;
    if selection != SELECTION_REGULAR || italic_angle != 0 {
        return Err(SystemError::Unmeasured);
    }
    let px = |units: i16| scaled(i32::from(units), ppem, face.upm).ok_or(SystemError::Unsized);
    let em_part = |divisor: u16| scaled(i32::from(face.upm.checked_div(divisor).unwrap_or(0)), ppem, face.upm).ok_or(SystemError::Unsized);
    let [left, bottom, right, top] = bounds;
    let mut words = vec![
        i32::from(if bold { SELECTION_BOLD } else { selection }),
        i32::from(embedding),
        i32::from(slope[0]),
        i32::from(slope[1]),
        0,
        i32::from(face.upm),
        px(typo[0])?,
        px(typo[1])?,
        px(typo[2])?,
        em_part(2)?,
        em_part(4)?,
        px(left)?,
        px(top)?,
        px(right)?,
        px(bottom)?,
        px(mac[0])?,
        px(mac[1])?,
        px(mac[2])?,
        i32::from(lowest_ppem),
    ];
    for units in subscript.into_iter().chain(superscript).chain(strikeout) {
        words.push(px(units)?);
    }
    words.push(px(underline[1])?);
    words.push(px(underline[0])?);
    Ok(words.into_iter().flat_map(i32::to_le_bytes).collect())
}

/// 機械のフォントの OUTLINETEXTMETRICA の全体 (文字列まで。詰め物は 0)。
///
/// # 契約
/// - 拒む: [`system::metrics`] と [`system::chars`] の拒むもの、[`dimensions`] と [`strings`] の拒むもの
/// - 後: otmSize は全体の大きさ、寸法は大きさの画素、文字列は 212 バイトの後ろ、広い形の大きさ @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 面はどの面でも (表を引いて並べるだけ)
#[flux_rs::spec(fn(&Gdi, SystemFace, &Font, CodePage) -> Result<Outline, SystemError>)]
fn whole(gdi: &Gdi, face: SystemFace, logical: &Font, code_page: CodePage) -> Result<Outline, SystemError> {
    let metrics = system::metrics(&gdi.system, face, logical)?;
    let system::Sized { file: _, face: found, code_page: _, size, bold, shell } = system::sized(&gdi.system, face, logical)?;
    if shell.is_some() {
        // 寸法が Tahoma のもので、面のファイルから作れない。測っていない。
        return Err(SystemError::Unmeasured);
    }
    let ppem = size.square().ok_or(SystemError::Unmeasured)?;
    let strings = strings(found, code_page)?;
    let [first, last, default, brk] = metrics.chars.ansi(code_page).ok_or(SystemError::Unmeasured)?;
    let mut bytes = vec![0; 4];
    bytes.extend(wire::textmetrica_bytes(super::system_longs(&metrics), [first, last, default, brk, 0, 0, 0, metrics.pitch_and_family, metrics.charset]));
    // tmCharSet の後ろの詰め物の 3 バイトと otmFiller。
    bytes.extend([0; 4]);
    bytes.extend(found.outline.panose);
    // PANOSE の後ろの詰め物。
    bytes.push(0);
    bytes.extend(dimensions(found, ppem, bold)?);
    let size = |len: usize| crate::guest::len32(len).ok_or(SystemError::Unsized);
    let mut at = FIXED_LEN;
    for text in &strings.ansi {
        bytes.extend(size(at)?.to_le_bytes());
        at = at.checked_add(text.len()).ok_or(SystemError::Unsized)?;
    }
    bytes.extend(strings.ansi.into_iter().flatten());
    Ok(Outline { ansi: sized_bytes(bytes, size(at)?), total: size(at)?, wide_total: size(strings.wide_total)? })
}

/// OUTLINETEXTMETRICW の全体: 大きさ、TEXTMETRICW の 60 バイト `text`、PANOSE、寸法、文字列の位置、文字列。
///
/// # 契約
/// - 拒む: [`dimensions`] と [`named`] の拒むもの、大きさが収まらなければ `Unsized`
/// - 後: 固定の 216 バイトと、NUL で終わる [`NAME_ORDER`] の順の四つの名前。名前の欄は構造の頭からの位置、頭の語は全体の大きさ @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは断る)
#[flux_rs::spec(fn(&Face, u32, bool, &[u8], CodePage) -> Result<Vec<u8>, SystemError>)]
pub(super) fn wide_whole(face: &Face, ppem: u32, bold: bool, text: &[u8], code_page: CodePage) -> Result<Vec<u8>, SystemError> {
    let size = |len: usize| crate::guest::len32(len).ok_or(SystemError::Unsized);
    let mut names = Vec::new();
    let mut offsets = Vec::new();
    for id in NAME_ORDER {
        offsets.extend(size(names.len().checked_add(WIDE_FIXED_LEN).ok_or(SystemError::Unsized)?)?.to_le_bytes());
        names.extend(named(face, id, code_page)?.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()));
    }
    let mut bytes = vec![0; 4];
    bytes.extend_from_slice(text);
    // 詰め物の 1 バイト (otmFiller)、PANOSE の 10 バイト、語の境までの 1 バイト。
    bytes.push(0);
    bytes.extend(face.outline.panose);
    bytes.push(0);
    bytes.extend(dimensions(face, ppem, bold)?);
    bytes.extend(offsets);
    bytes.extend(names);
    let whole = size(bytes.len())?;
    Ok(sized_bytes(bytes, whole))
}

/// 初めの DWORD (otmSize) を `size` にする。
///
/// # 契約
/// - 後: 初めの 4 バイトが `size` で、後ろは同じ
///
/// 篩型で絞らない: 切れ端はどの長さでも (初めを書き換えるだけ)
#[flux_rs::spec(fn(Vec<u8>, u32) -> Vec<u8>)]
fn sized_bytes(mut bytes: Vec<u8>, size: u32) -> Vec<u8> {
    for (slot, byte) in bytes.iter_mut().zip(size.to_le_bytes()) {
        *slot = byte;
    }
    bytes
}

/// 大きさ `room` の出力先への答え。
#[derive(Debug, PartialEq, Eq)]
enum Fit {
    /// otmSize も入らない: OUTLINETEXTMETRICW の大きさの下のこのバイト数を書く。
    Sliver(usize),
    /// この大きさの初めの部分だけを書く (文字列の位置は 0)。
    Head(usize),
    /// 全体を書く。
    Whole,
    /// 構造体は入るが文字列が入らない (ERROR_CAN_NOT_COMPLETE)。
    Short,
}

/// 全体の大きさ `total` を大きさ `room` の出力先へどう書くか。
///
/// # 契約
/// - 後: `total` 以上なら全体、3 以下なら `Sliver`、212 以下なら初めの `room` バイト、その間は `Short` @kani(gdi_outline_fits) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(usize, usize) -> Fit)]
const fn fit(total: usize, room: usize) -> Fit {
    if room >= total {
        Fit::Whole
    } else if room < 4 {
        Fit::Sliver(room)
    } else if room <= FIXED_LEN {
        Fit::Head(room)
    } else {
        Fit::Short
    }
}

/// `GetOutlineTextMetricsA(DC, 大きさ, 出力先)`。
///
/// # 契約
/// - 拒む: DC でないハンドル、機械のフォントでないフォント、[`whole`] の拒むもの、書けない出力先なら `End`
/// - 後: NULL の DC は 0 と ERROR_INVALID_HANDLE。他は出力先が NULL なら全体の大きさ、[`fit`] の部分を書いてその大きさ。文字列だけが入らなければ otmSize と文字列の位置を 0 にした構造体を書いて 0 と ERROR_CAN_NOT_COMPLETE。他は最後のエラーを変えない @test(sake::guests outlinetm_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_outline_text_metrics_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, room, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetOutlineTextMetricsA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let code_page = ctx.core().code_page;
    let Some((face, logical)) = sysfont_of(ctx.dll(), dc) else {
        return Err(unsupported(API, Gdi32Case::UnmeasuredSystemFont));
    };
    let Outline { ansi: bytes, total, wide_total } = whole(ctx.dll(), face, logical, code_page).map_err(|error| system_error(API, error))?;
    if out == 0 {
        return Ok(Reply::Return(total));
    }
    let (bytes, reply) = match fit(bytes.len(), crate::guest::host_len(room)) {
        Fit::Whole => (bytes, Some(total)),
        Fit::Sliver(len) => {
            let mut bytes = sized_bytes(bytes, wide_total);
            bytes.truncate(len);
            (bytes, Some(room))
        }
        Fit::Head(len) => (head(bytes, room, len), Some(room)),
        Fit::Short => (head(bytes, 0, FIXED_LEN), None),
    };
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    match reply {
        Some(size) => Ok(Reply::Return(size)),
        None => ctx.fail(WinError::CAN_NOT_COMPLETE, 0),
    }
}

/// 文字列の位置を 0 にした構造体の初めの `len` バイト (otmSize は `size`)。
///
/// # 契約
/// - 後: 212 バイトまでの `len` バイト @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 長さはどの値でも (切るだけ)
#[flux_rs::spec(fn(Vec<u8>, u32, usize) -> Vec<u8>)]
fn head(mut bytes: Vec<u8>, size: u32, len: usize) -> Vec<u8> {
    bytes.truncate(FIXED_LEN);
    for byte in bytes.iter_mut().skip(OFFSETS_AT) {
        *byte = 0;
    }
    let mut bytes = sized_bytes(bytes, size);
    bytes.truncate(len);
    bytes
}

#[cfg(kani)]
mod proofs;
