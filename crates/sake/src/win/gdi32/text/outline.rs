//! W の文字の関数: 輪郭の書体の寸法 (GetOutlineTextMetricsW) と文字の幅 (GetCharABCWidthsFloatW)。
//!
//! 日本語の Windows (808 の PC、guest/widefont.ja-golden) で、体験版 47d8 と同じ高さ 64・幅 32・太さ 100・文字集合
//! DEFAULT_CHARSET・品質 PROOF の「ＭＳ ゴシック」を 8 ビットの DIB の DC に選んで測った。測った形
//! ([`system::bilevel::measured`]) の他は断る。

use super::outlinetm::wide_whole;
use super::system::{self, SHIFTJIS_CHARSET, SystemError};
use super::{sysfont_of, system_error, system_longs, wire, written_true};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::draw::draw_target;
use crate::win::gdi32::surface::Depth;

/// 輪郭の書体の寸法と文字の幅の W の関数。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "GetOutlineTextMetricsW", get_outline_text_metrics_w),
    api!(Gdi32, "GetCharABCWidthsFloatW", get_char_abc_widths_float_w),
];

/// DEFAULT_CHARSET。
const DEFAULT_CHARSET: u8 = 1;
/// 大きさの足りない出力先の、測った大きさ。
const TRUNCATED: u32 = 212;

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
    let m = system::metrics(files, at, logical, charset, code_page).map_err(refuse)?;
    let chars = system::wide_chars(m.char_range, charset, code_page).ok_or_else(unmeasured)?;
    let text = wire::textmetricw_bytes(system_longs(&m), chars, [0, 0, 0, m.pitch_and_family, charset]);
    let bytes = wide_whole(found.face, found.size.square().ok_or_else(unmeasured)?, found.bold, &text, code_page).map_err(refuse)?;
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
    let code_page = ctx.core().code_page;
    let (before, width, after) = system::bilevel::abc(&ctx.dll().system, at, logical, code_page, first).map_err(|error| system_error(API, error))?;
    let mut bytes = Vec::with_capacity(12);
    for pixels in [before, width, after] {
        bytes.extend_from_slice(&float_bytes(pixels).ok_or(unsupported(API, Gdi32Case::TooWide))?);
    }
    written_true(ctx, API, out, &bytes)
}

#[cfg(kani)]
mod proofs;
