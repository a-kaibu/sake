//! UTF-16 の文字列の幅と高さ: GetTextExtentPointW・GetTextExtentPoint32W・GetTextExtentExPointW。
//!
//! 規則は CI の Windows で、メモリのフォントと MS ゴシックの三つの面を測った (guest/textspan.golden、docs/measured/gdi32.md)。

use crate::win::args::{DataLength, Extent, Hdc};
use super::smooth::text_trace;
use super::widths::{Fonted, fonted, is_no_dc};
use super::{control, draw, metrics, sysfont_of, system, wire, written_true};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::api::dc_ref_of;

/// 文字列の寸法の W の関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "GetTextExtentPointW", get_text_extent_point_w),
    api!(Gdi32, "GetTextExtentPoint32W", get_text_extent_point32_w),
    api!(Gdi32, "GetTextExtentExPointW", get_text_extent_ex_point_w),
];

/// 測った文字列。
struct Measured {
    /// 各々の字の終わりまでの幅。
    ends: Vec<i32>,
    /// 行の高さ。
    height: i32,
    /// 負の最大の幅を、限りの無い幅と読むか (1252 の SYSTEM_FONT)。
    endless: bool,
}

/// 字の幅 `width` に、文字の間隔 `extra` を足した幅を、それまでの幅 `end` に足す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 間隔が負でも、幅のある字は 1 画素は進む @kani(gdi_text_steps) @test(sake::guests textspan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (溢れは断る)
fn stepped(end: i32, width: i32, extra: i32) -> Option<i32> {
    let step = metrics::memfont_extra(i64::from(width), i64::from(extra));
    i32::try_from(i64::from(end).checked_add(step)?).ok()
}

/// 幅の並び `ends` のうち、幅 `most` に収まる字の数。
///
/// # 契約
/// - 後: 頭から続けて `most` を超えない字の数 @kani(gdi_text_fit) @test(sake::guests textspan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (比べるだけ)
pub(super) fn fitting<T: Copy + Into<i64>>(ends: &[T], most: i32) -> usize {
    let mut count = 0usize;
    for end in ends {
        if (*end).into() > i64::from(most) {
            break;
        }
        count = count.saturating_add(1);
    }
    count
}

/// `dc` のフォントで幅の無いタブ・CR・LF か ([`control::is_flat`])。
///
/// # 契約
/// - 後: 幅を測った日本語の書体の、幅の無いタブ・CR・LF なら真 @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 番号と文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, u32, u16) -> bool)]
fn flat(gdi: &Gdi, dc: u32, unit: u16) -> bool {
    super::TextDc::new(gdi, "GetTextExtent", dc).ok().and_then(|dc| sysfont_of(gdi, dc)).and_then(|(face, logical)| system::japanese::japanese_scale(&gdi.system, face, logical).ok()).is_some_and(|(ppem, bold)| control::is_flat(ppem, bold, unit))
}

/// `dc` のフォントで測った文字列 `text`。
///
/// # 契約
/// - 拒む: [`fonted`] の拒むもの、[`flat`] でない制御文字とサロゲート、面に無い字 (Windows は機械につないだ別のフォントの字を使う)、[`Fonted::height`] の拒む SYSTEM_FONT、点の文字のフォントの [`Raster::unit_step`](super::raster::Raster::unit_step) の拒む文字、機械のフォントの負の間隔、溢れる幅なら `End`
/// - 後: 字ごとの終わりの幅と行の高さ @test(sake::guests westfont::the_default_host_matches_windows) @test(sake::guests textspan::the_default_host_matches_windows) @test(sake::guests fonttrial::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn measured(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, text: &[u16]) -> Result<Measured, End> {
    let extra = dc_ref_of(ctx.dll(), api, dc)?.attributes.extra;
    let font = fonted(ctx, api, dc)?;
    let height = font.height(api)?;
    if let Fonted::Raster(raster) = font {
        let mut ends = Vec::with_capacity(text.len());
        let mut end = 0i64;
        for unit in text {
            let step = raster.unit_step(*unit, extra != 0).map_err(|case| unsupported(api, case))?;
            end = end.saturating_add(draw::spaced(step, i64::from(extra)));
            ends.push(i32::try_from(end).map_err(|_| unsupported(api, Gdi32Case::TooWide))?);
        }
        return Ok(Measured { ends, height, endless: true });
    }
    if extra < 0 && matches!(font, Fonted::Machine(..)) {
        return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
    }
    let (mut end, mut ends) = (0i32, Vec::with_capacity(text.len()));
    for unit in text {
        match unit {
            0..=0x1F | 0x7F if extra == 0 && flat(ctx.dll(), dc, *unit) => {
                ends.push(end);
                continue;
            }
            0..=0x1F | 0x7F => return Err(unsupported(api, Gdi32Case::ControlCharacter)),
            0xD800..=0xDFFF => return Err(unsupported(api, Gdi32Case::UnmeasuredCharacter)),
            _ => {}
        }
        let width = font.own_width(api, u32::from(*unit))?;
        end = stepped(end, width, extra).ok_or(unsupported(api, Gdi32Case::TooWide))?;
        ends.push(end);
    }
    Ok(Measured { ends, height, endless: false })
}

/// ゲストの文字列。
///
/// # 契約
/// - 拒む: 負の長さ、読めない文字列なら `End`
/// - 後: `len` 個の単位 @test(sake::guests textspan::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<u16>, End>)]
pub(super) fn read_units(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u16>, End> {
    if len.cast_signed() < 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = usize::try_from(len).ok().and_then(|len| len.checked_mul(2)).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), bytes).or_unsupported(api, Gdi32Case::UnreadableString)?;
    Ok(bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
}

/// 幅と高さを書く二つの関数の答え。
///
/// Windows は ASCII だけの文字列を別の道で測るので、DC でないハンドルのエラーが文字で違う。
///
/// # 契約
/// - 拒む: [`read_units`]・[`measured`] の拒むもの、書けない出力先なら `End`
/// - 後: 空の文字列は (DC でないハンドルでも) (0, 0) を書いて TRUE。DC でないハンドルは FALSE で、ASCII だけなら ERROR_INVALID_PARAMETER、他は NULL なら最後のエラーを変えず、NULL でなければ ERROR_INVALID_HANDLE。他は幅と高さを書いて TRUE で、最後のエラーは 0 @test(sake::guests textspan::the_default_host_matches_windows) @test(sake::guests fonttrial::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — SIZE を書いた後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 4]) -> Result<Reply, End>)]
fn spanned(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, text, len, out]: [u32; 4]) -> Result<Reply, End> {
    let units = read_units(ctx, api, text, len)?;
    if units.is_empty() {
        return written_true(ctx, api, out, &wire::size_bytes(0, 0));
    }
    if is_no_dc(ctx.dll(), dc) {
        return match (units.iter().all(|unit| *unit < 0x80), dc) {
            (true, _) => ctx.fail(WinError::INVALID_PARAMETER, 0),
            (false, 0) => Ok(Reply::Return(0)),
            (false, _) => ctx.fail(WinError::INVALID_HANDLE, 0),
        };
    }
    ctx.dll_mut().text_used(dc, text_trace(&units));
    let found = measured(ctx, api, dc, &units)?;
    let width = found.ends.last().copied().unwrap_or(0);
    let reply = written_true(ctx, api, out, &wire::size_bytes(width, found.height))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(reply)
}

/// GetTextExtentPointW: UTF-16 の文字列の幅と高さ。
///
/// # 契約
/// - 拒む: [`spanned`] の拒むもの
/// - 後: [`spanned`] の答え @test(sake::guests textspan::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`spanned`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_extent_point_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out): (Hdc, Va, DataLength, Va)) -> Result<Reply, End> {
    spanned(ctx, "GetTextExtentPointW", [dc.0, text.get(), len.0, out.get()])
}

/// GetTextExtentPoint32W: UTF-16 の文字列の幅と高さ。
///
/// # 契約
/// - 拒む: [`spanned`] の拒むもの
/// - 後: [`spanned`] の答え @test(sake::guests textspan::the_default_host_matches_windows) @test(sake::guests fonttrial::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`spanned`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_extent_point32_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out): (Hdc, Va, DataLength, Va)) -> Result<Reply, End> {
    spanned(ctx, "GetTextExtentPoint32W", [dc.0, text.get(), len.0, out.get()])
}

/// GetTextExtentExPointW: UTF-16 の文字列の幅と高さと、最大の幅に収まる字の数と、そこまでの字ごとの幅。
///
/// # 契約
/// - 拒む: [`read_units`]・[`measured`] の拒むもの、書けない出力先なら `End`
/// - 後: NULL の DC は最後のエラーを変えずに FALSE。空の文字列は (DC でない生きたオブジェクトでも) 収まる数 0 と (0, 0) を書いて TRUE。DC でない生きたオブジェクトは ERROR_INVALID_HANDLE で FALSE。
///   他は最後のエラーを 0 にし、最大の幅が負なら (1252 の SYSTEM_FONT は限りの無い幅と読み、他は) (収まる数の出力先があれば) 何も書かずに FALSE、負でなければ収まる数・そこまでの幅・全体の寸法を書いて TRUE。
///   収まる数の出力先が NULL なら最大の幅は見ず、全ての字の幅を書く @test(sake::guests textspan::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Reply, End>)]
fn get_text_extent_ex_point_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, most, fit, steps, out): (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentExPointW";
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let units = read_units(ctx, API, text.get(), len.0)?;
    if units.is_empty() {
        if fit.get() != 0 {
            written_true(ctx, API, fit.get(), &[0; 4])?;
        }
        return written_true(ctx, API, out.get(), &wire::size_bytes(0, 0));
    }
    if is_no_dc(ctx.dll(), dc.0) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    ctx.dll_mut().text_used(dc.0, text_trace(&units));
    let found = measured(ctx, API, dc.0, &units)?;
    let most = most.0;
    if fit.get() != 0 && most < 0 && !found.endless {
        return ctx.fail(WinError::SUCCESS, 0);
    }
    let count = if fit.get() == 0 || most < 0 { found.ends.len() } else { fitting(&found.ends, most) };
    if fit.get() != 0 {
        let count = u32::try_from(count).map_err(|_| unsupported(API, Gdi32Case::TooWide))?;
        written_true(ctx, API, fit.get(), &count.to_le_bytes())?;
    }
    if steps.get() != 0 && count != 0 {
        let mut bytes = Vec::new();
        for end in found.ends.iter().take(count) {
            bytes.extend_from_slice(&end.to_le_bytes());
        }
        written_true(ctx, API, steps.get(), &bytes)?;
    }
    let width = found.ends.last().copied().unwrap_or(0);
    let reply = written_true(ctx, API, out.get(), &wire::size_bytes(width, found.height))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(reply)
}

#[cfg(kani)]
mod proofs;
