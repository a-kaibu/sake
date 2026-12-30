//! 色の変換の関数 (ColorRGBToHLS・ColorHLSToRGB・ColorAdjustLuma)。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Change, Hls, adjust_luma, hls_to_rgb, rgb_to_hls};

sake_winapi::word_args! {
    u32, std::convert::identity;
    /// COLORREF の値。
    Color,
    /// 色相・明度・彩度 (WORD の引数。上の 16 ビットは見ない)。
    Level,
    /// 真偽の引数。
    Flag,
}

sake_winapi::word_args! {
    i32, u32::cast_signed;
    /// 明るさを変える量。
    Amount,
}

sake_winapi::portable_low!(Amount, Level, Color, Flag);

/// ColorRGBToHLS (色の色相・明度・彩度を三つの WORD へ書く)。
///
/// # 契約
/// - 拒む: 書き先が書けなければ例外
/// - 後: 色相・明度・彩度の順に `rgb_to_hls` の値 @test(sake-shlwapi-core::color tests::the_parts_are_written_in_order) @test(sake::guests colorhls::the_default_host_matches_windows)
/// - 失敗: 変えうる guest — 前の書き先は書いてある
pub fn color_rgb_to_hls(mut guest: Guest<'_>, (color, hue, luminance, saturation): (Color, Va, Va, Va)) -> Result<Answer, Halt> {
    let hls = rgb_to_hls(color.0);
    guest.write(hue, &hls.hue.to_le_bytes())?;
    guest.write(luminance, &hls.luminance.to_le_bytes())?;
    guest.write(saturation, &hls.saturation.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// ColorHLSToRGB (色相・明度・彩度の COLORREF)。
///
/// # 契約
/// - 後: 引数の下の 16 ビットの `hls_to_rgb` の値 @test(sake-shlwapi-core::color tests::only_the_low_words_are_taken) @test(sake::guests colorhls::the_default_host_matches_windows)
pub fn color_hls_to_rgb((): (), (hue, luminance, saturation): (Level, Level, Level)) -> Result<Answer, Halt> {
    let word = |level: Level| {
        let [low, high, ..] = level.0.to_le_bytes();
        u16::from_le_bytes([low, high])
    };
    Ok(Answer::new(hls_to_rgb(Hls { hue: word(hue), luminance: word(luminance), saturation: word(saturation) })))
}

/// ColorAdjustLuma (色の明るさを変える)。
///
/// # 契約
/// - 後: `adjust_luma` の値 @test(sake-shlwapi-core::color tests::a_nonzero_flag_scales) @test(sake::guests colorhls::the_default_host_matches_windows)
pub fn color_adjust_luma((): (), (color, amount, scaled): (Color, Amount, Flag)) -> Result<Answer, Halt> {
    Ok(Answer::new(adjust_luma(color.0, Change { amount: amount.0, scaled: scaled.0 != 0 })))
}
