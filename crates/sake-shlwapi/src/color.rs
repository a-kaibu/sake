//! 色の変換の関数。計算は `sake_shlwapi_core::color`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_shlwapi_core::color::{Change, Hls, adjust_luma, hls_to_rgb, rgb_to_hls};

use super::Shlwapi;

sake::word_args! {
    u32, std::convert::identity;
    /// COLORREF の値。
    Color,
    /// 色相・明度・彩度 (WORD の引数。上の 16 ビットは見ない)。
    Level,
    /// 真偽の引数。
    Flag,
}

sake::word_args! {
    i32, u32::cast_signed;
    /// 明るさを変える量。
    Amount,
}

/// 色の変換の関数。
pub static APIS: [Api; 3] = [
    api!(Shlwapi, "ColorRGBToHLS", portable color_rgb_to_hls),
    api!(Shlwapi, "ColorHLSToRGB", portable color_hls_to_rgb),
    api!(Shlwapi, "ColorAdjustLuma", portable color_adjust_luma),
];

/// ColorRGBToHLS (色の色相・明度・彩度を三つの WORD へ書く)。
///
/// # 契約
/// - 拒む: 書き先が書けなければ例外
/// - 後: 色相・明度・彩度の順に `rgb_to_hls` の値 @test(sake::guests colorhls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の書き先は書いてある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Color, Va, Va, Va)) -> Result<Reply, End>)]
fn color_rgb_to_hls(ctx: &mut Ctx<'_, '_, Shlwapi>, (color, hue, luminance, saturation): (Color, Va, Va, Va)) -> Result<Reply, End> {
    let hls = rgb_to_hls(color.0);
    if let Err(raise) = ctx.write_or_raise(hue, &hls.hue.to_le_bytes())? {
        return Ok(raise);
    }
    if let Err(raise) = ctx.write_or_raise(luminance, &hls.luminance.to_le_bytes())? {
        return Ok(raise);
    }
    Ok(Reply::after(ctx.write_or_raise(saturation, &hls.saturation.to_le_bytes())?, Reply::Return(0)))
}

/// ColorHLSToRGB (色相・明度・彩度の COLORREF)。
///
/// # 契約
/// - 後: `hls_to_rgb` の値 @test(sake::guests colorhls::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (下の 16 ビットを見るだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Level, Level, Level)) -> Result<Reply, End>)]
fn color_hls_to_rgb(_: &mut Ctx<'_, '_, Shlwapi>, (hue, luminance, saturation): (Level, Level, Level)) -> Result<Reply, End> {
    let word = |level: Level| {
        let [low, high, ..] = level.0.to_le_bytes();
        u16::from_le_bytes([low, high])
    };
    Ok(Reply::Return(hls_to_rgb(Hls { hue: word(hue), luminance: word(luminance), saturation: word(saturation) })))
}

/// ColorAdjustLuma (色の明るさを変える)。
///
/// # 契約
/// - 後: `adjust_luma` の値 @test(sake::guests colorhls::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Color, Amount, Flag)) -> Result<Reply, End>)]
fn color_adjust_luma(_: &mut Ctx<'_, '_, Shlwapi>, (color, amount, scaled): (Color, Amount, Flag)) -> Result<Reply, End> {
    Ok(Reply::Return(adjust_luma(color.0, Change { amount: amount.0, scaled: scaled.0 != 0 })))
}

sake::portable_low!(Amount, Level, Color, Flag);
