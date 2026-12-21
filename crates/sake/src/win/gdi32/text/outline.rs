//! W の文字の関数: 輪郭の書体の寸法 (GetOutlineTextMetricsW) と文字の幅 (GetCharABCWidthsFloatW・GetTextExtentPoint32W)。
//!
//! 日本語の Windows (808 の PC、guest/widefont.ja-golden) で、体験版 47d8 と同じ高さ 64・幅 32・太さ 100・文字集合
//! DEFAULT_CHARSET・品質 PROOF の「ＭＳ ゴシック」を 8 ビットの DIB の DC に選んで測った。測った形
//! ([`system::bilevel::measured`]) の他は断る。

use super::cleartype::nearest;
use super::sysface::{Face, FontFile, spelling};
use super::system::{self, SHIFTJIS_CHARSET, SystemError};
use super::ttf::Reader;
use super::{sysfont_of, system_error, system_longs, wire, written_true};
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
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::draw::draw_target;
use crate::win::gdi32::surface::Depth;

/// 輪郭の書体の寸法と文字の幅の W の関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "GetOutlineTextMetricsW", get_outline_text_metrics_w),
    api!(Gdi32, "GetCharABCWidthsFloatW", get_char_abc_widths_float_w),
    api!(Gdi32, "GetTextExtentPoint32W", get_text_extent_point32_w),
];

/// DEFAULT_CHARSET。
const DEFAULT_CHARSET: u8 = 1;
/// OUTLINETEXTMETRICW の固定の部分の大きさ (名前はこの後ろに続く)。
const FIXED: usize = 216;
/// 大きさの足りない出力先の、測った大きさ。
const TRUNCATED: u32 = 212;
/// 名前表の日本語 (0x411)。
const JAPANESE: u16 = 0x411;
/// 名前表の番号: ファミリ、全体の名前、形、識別の名前 (OUTLINETEXTMETRICW の名前の並びの順)。
const NAMES: [u16; 4] = [1, 4, 2, 3];

/// 頼んだ文字集合 `charset` が、既定の ANSI コードページ `code_page` の画面で選ぶ文字集合。
///
/// # 契約
/// - 拒む: 932 の画面の DEFAULT_CHARSET と SHIFTJIS_CHARSET の他は測っていないので `None`
/// - 後: SHIFTJIS_CHARSET @kani(gdi_resolved_charset) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8, CodePage) -> Option<u8>)]
const fn resolved_charset(charset: u8, code_page: CodePage) -> Option<u8> {
    match (charset, code_page) {
        (DEFAULT_CHARSET | SHIFTJIS_CHARSET, CodePage::Japanese) => Some(SHIFTJIS_CHARSET),
        _ => None,
    }
}

/// W の関数の文字列の単位。
///
/// # 契約
/// - 拒む: 負の長さは `NegativeLength`、空の文字列は `UnmeasuredWideFont`、読めない文字列は `UnreadableString`
/// - 後: 長さの分の UTF-16 の単位 @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<u16>, End>)]
pub(super) fn wide_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u16>, End> {
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Err(unsupported(api, Gdi32Case::UnmeasuredWideFont));
    }
    let bytes = usize::try_from(len).ok().and_then(|len| len.checked_mul(2)).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), bytes).or_unsupported(api, Gdi32Case::UnreadableString)?;
    Ok(bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
}

/// 機械のフォントの面 `face` の、em が `ppem` 画素で文字集合 `charset` の OUTLINETEXTMETRICW と後ろの日本語の名前。
///
/// `text` は TEXTMETRICW の 60 バイト。測った 64 画素では、どの寸法も em の単位の値を拡大して近い整数 (半分は 0 から遠い方) に
/// した値で、大文字の高さは em の半分、小文字の高さは em の 1/4 になる。
///
/// # 契約
/// - 拒む: head・hhea・OS/2・post・名前表を読めないか、日本語の四つの名前が揃わなければ `None`
/// - 後: 固定の 216 バイトと、NUL で終わる四つの名前。名前の欄は構造の頭からの位置、頭の語は全体の大きさ @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは断る)
#[flux_rs::spec(fn(&FontFile, &Face, u32, &[u8]) -> Option<Vec<u8>>)]
fn outline_metrics(file: &FontFile, face: &Face, ppem: u32, text: &[u8]) -> Option<Vec<u8>> {
    let tables = file.tables(face)?;
    let (head, hhea, os2, post) = (tables.get(*b"head")?, tables.get(*b"hhea")?, tables.get(*b"OS/2")?, tables.get(*b"post")?);
    let size = |table: &Reader<'_>, at: usize| {
        let units = i64::from(table.i16(at)?).checked_mul(i64::from(ppem))?;
        i32::try_from(nearest(units, i64::from(face.upm))).ok()
    };
    let part = |of: u32| i32::try_from(ppem.checked_div(of)?).ok();
    let mut names = Vec::new();
    let mut offsets = [0i32; 4];
    for (offset, name) in offsets.iter_mut().zip(NAMES) {
        *offset = i32::try_from(names.len().checked_add(FIXED)?).ok()?;
        for unit in spelling(&tables.get(*b"name")?, name, JAPANESE)?.into_iter().chain([0]) {
            names.extend_from_slice(&unit.to_le_bytes());
        }
    }
    let [family, full, style, unique] = offsets;
    let words: [i32; 35] = [
        // otmfsSelection、otmfsType、傾きの縦と横、otmItalicAngle、otmEMSquare。
        i32::from(os2.u16(62)?),
        i32::from(os2.u16(8)?),
        i32::from(hhea.i16(18)?),
        i32::from(hhea.i16(20)?),
        i32::from(post.i16(4)?).checked_mul(10)?,
        i32::from(face.upm),
        // 活字の上・下・行間、大文字と小文字の高さ。
        size(&os2, 68)?,
        size(&os2, 70)?,
        size(&os2, 72)?,
        part(2)?,
        part(4)?,
        // 全てのグリフの外枠 (左・上・右・下)。
        size(&head, 36)?,
        size(&head, 42)?,
        size(&head, 40)?,
        size(&head, 38)?,
        // hhea の上・下・行間、一番小さい大きさ。
        size(&hhea, 4)?,
        size(&hhea, 6)?,
        size(&hhea, 8)?,
        i32::from(head.u16(46)?),
        // 下付きと上付きの大きさと位置。
        size(&os2, 10)?,
        size(&os2, 12)?,
        size(&os2, 14)?,
        size(&os2, 16)?,
        size(&os2, 18)?,
        size(&os2, 20)?,
        size(&os2, 22)?,
        size(&os2, 24)?,
        // 打ち消し線と下線の太さと位置。
        size(&os2, 26)?,
        size(&os2, 28)?,
        size(&post, 10)?,
        size(&post, 8)?,
        family,
        full,
        style,
        unique,
    ];
    let whole = u32::try_from(FIXED.checked_add(names.len())?).ok()?;
    let mut bytes = Vec::with_capacity(FIXED);
    bytes.extend_from_slice(&whole.to_le_bytes());
    bytes.extend_from_slice(text);
    // 詰め物の 1 バイト、PANOSE の 10 バイト、語の境までの 1 バイト。
    bytes.push(0);
    bytes.extend_from_slice(os2.bytes.get(32..42)?);
    bytes.push(0);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&names);
    Some(bytes)
}

/// GetOutlineTextMetricsW: 輪郭の書体の寸法と名前。
///
/// # 契約
/// - 拒む: DC でないハンドル、機械のフォントでないか測った形 ([`system::bilevel::measured`]) でないフォント、932 でない画面、
///   NULL の出力先の 0 でない大きさ、216 と名前の全体の大きさと 212 の他の大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら全体の大きさ。他は大きさの分だけ書いて、大きさ (全体が収まれば全体の大きさ) を返す。最後のエラーは変えない @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_outline_text_metrics_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, size, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetOutlineTextMetricsW";
    let unmeasured = || unsupported(API, Gdi32Case::UnmeasuredWideFont);
    dc_ref_of(ctx.dll(), API, dc)?;
    let code_page = ctx.core().code_page;
    let (at, logical) = sysfont_of(ctx.dll(), dc).ok_or_else(unmeasured)?;
    let refuse = |error: SystemError| system_error(API, error);
    let files = &ctx.dll().system;
    let found = system::bilevel::measured(files, at, logical).map_err(refuse)?;
    let charset = resolved_charset(logical.charset(), code_page).ok_or_else(unmeasured)?;
    let m = system::metrics(files, at, logical, charset).map_err(refuse)?;
    let chars = system::wide_chars(m.char_range, charset).ok_or_else(unmeasured)?;
    let text = wire::textmetricw_bytes(system_longs(&m), chars, [0, 0, 0, m.pitch_and_family, charset]);
    let bytes = outline_metrics(found.file(), found.face(), found.ppem(), &text).ok_or_else(unmeasured)?;
    let whole = u32::try_from(bytes.len()).map_err(|_| unmeasured())?;
    match (out, size) {
        (0, 0) => Ok(Reply::Return(whole)),
        (0, _) => Err(unmeasured()),
        (_, size) if size == whole || size == TRUNCATED => {
            let written = usize::try_from(size).ok().and_then(|size| bytes.get(..size)).ok_or_else(unmeasured)?;
            written_true(ctx, API, out, written)?;
            Ok(Reply::Return(size))
        }
        _ => Err(unmeasured()),
    }
}

/// 32 ビットの浮動小数点の値にした画素の数。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None`
/// - 後: 同じ値の IEEE 754 の 4 バイト @kani(gdi_pixels_as_float)
///
/// 篩型で絞らない: 値はどの値でも (範囲の外は断る)
#[flux_rs::spec(fn(i32) -> Option<[u8; 4]>)]
fn float_bytes(pixels: i32) -> Option<[u8; 4]> {
    i16::try_from(pixels).ok().map(|pixels| f32::from(pixels).to_le_bytes())
}

/// GetCharABCWidthsFloatW: 文字の前の隙間・字の幅・後ろの隙間 (FLOAT)。
///
/// # 契約
/// - 拒む: DC でないハンドル、8 ビットの DIB の他の面、機械のフォントでないか測った形でないフォント、二つ以上か逆の範囲、
///   面に無いか輪郭の無い文字、書けない出力先なら `End`
/// - 後: [`system::bilevel::abc`] の三つを ABCFLOAT に書いて TRUE。最後のエラーは変えない @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_char_abc_widths_float_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetCharABCWidthsFloatW";
    let unmeasured = || unsupported(API, Gdi32Case::UnmeasuredWideFont);
    dc_ref_of(ctx.dll(), API, dc)?;
    let (at, logical) = sysfont_of(ctx.dll(), dc).ok_or_else(unmeasured)?;
    if first != last || draw_target(ctx, API, dc)?.pixels.layout().depth() != Depth::Indexed8 {
        return Err(unmeasured());
    }
    let (before, width, after) = system::bilevel::abc(&ctx.dll().system, at, logical, first).map_err(|error| system_error(API, error))?;
    let mut bytes = Vec::with_capacity(12);
    for pixels in [before, width, after] {
        bytes.extend_from_slice(&float_bytes(pixels).ok_or(unsupported(API, Gdi32Case::TooWide))?);
    }
    written_true(ctx, API, out, &bytes)
}

/// GetTextExtentPoint32W: 文字列の幅と高さ。
///
/// # 契約
/// - 拒む: DC でないハンドル、[`wide_text`] の拒む文字列、文字の間隔、機械のフォントでないか測った形でないフォント、面に無い文字、書けない出力先なら `End`
/// - 後: 送り幅の和と tmHeight を SIZE に書いて TRUE。最後のエラーは 0 @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_text_extent_point32_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32W";
    let extra = dc_ref_of(ctx.dll(), API, dc)?.attributes.extra;
    let units = wide_text(ctx, API, text, len)?;
    let (at, logical) = sysfont_of(ctx.dll(), dc).filter(|_| extra == 0).ok_or(unsupported(API, Gdi32Case::UnmeasuredWideFont))?;
    let files = &ctx.dll().system;
    let refuse = |error: SystemError| system_error(API, error);
    system::bilevel::measured(files, at, logical).map_err(refuse)?;
    let mut width = 0i32;
    for unit in units {
        width = width.checked_add(system::advance(files, at, logical, u32::from(unit)).map_err(refuse)?).ok_or(unsupported(API, Gdi32Case::TooWide))?;
    }
    let height = system::height(files, at, logical).map_err(refuse)?;
    let reply = written_true(ctx, API, out, &wire::size_bytes(width, height))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(reply)
}

#[cfg(kani)]
mod proofs;
