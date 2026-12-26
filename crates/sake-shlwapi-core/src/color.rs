//! 色の変換 (ColorRGBToHLS・ColorHLSToRGB・ColorAdjustLuma)。色相・明度・彩度は 0 から [`HLS_MAX`]。
//!
//! 式は Microsoft の文書 (KB29240) の整数の変換で、割り算は 0 の方へ切り捨てる。16 ビットで回り込む所は実機 (guest/colorhls.golden) に合わせる。

#[cfg(test)]
mod tests;

use sake_num::{Absent, Clamped, OrAbsent};

/// 色相・明度・彩度の最大。
pub const HLS_MAX: i64 = 240;

/// RGB の要素の最大。
const RGB_MAX: i64 = 255;

/// 色味の無い色の色相。
const UNDEFINED_HUE: u16 = 160;

/// 色相・明度・彩度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hls {
    /// 色相。
    pub hue: u16,
    /// 明度。
    pub luminance: u16,
    /// 彩度。
    pub saturation: u16,
}

/// ColorAdjustLuma の明るさの変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// 変える量 (1000 分の 1 単位)。
    pub amount: i32,
    /// 残りの明るさ (か今の明るさ) に対する割合で変える。
    pub scaled: bool,
}

fn div(value: i64, by: i64) -> i64 {
    value.checked_div(by).absent(Absent::DividedByZero, 0)
}

fn word(value: i64) -> u16 {
    u16::clamped(value.max(0))
}

/// COLORREF (0x00BBGGRR、上のバイトは見ない) の色相・明度・彩度。
///
/// # 契約
/// - 後: どれも 0 から [`HLS_MAX`]。色味の無い色の色相は 160、彩度は 0 @test(sake-shlwapi-core::color tests::hls_stays_in_range) @test(sake::guests colorhls::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (下の 3 バイトを見るだけ)
#[must_use]
pub fn rgb_to_hls(colorref: u32) -> Hls {
    let [red, green, blue, _] = colorref.to_le_bytes().map(i64::from);
    let high = red.max(green).max(blue);
    let low = red.min(green).min(blue);
    let sum = high.saturating_add(low);
    let spread = high.saturating_sub(low);
    let luminance = div(sum.saturating_mul(HLS_MAX).saturating_add(RGB_MAX), RGB_MAX.saturating_mul(2));
    if spread == 0 {
        return Hls { hue: UNDEFINED_HUE, luminance: word(luminance), saturation: 0 };
    }
    let base = if luminance <= HLS_MAX / 2 { sum } else { (RGB_MAX * 2).saturating_sub(sum) };
    let saturation = div(spread.saturating_mul(HLS_MAX).saturating_add(base / 2), base);
    let delta = |value: i64| div(high.saturating_sub(value).saturating_mul(HLS_MAX / 6).saturating_add(spread / 2), spread);
    let hue = if red == high {
        delta(blue).saturating_sub(delta(green))
    } else if green == high {
        (HLS_MAX / 3).saturating_add(delta(red)).saturating_sub(delta(blue))
    } else {
        (2 * HLS_MAX / 3).saturating_add(delta(green)).saturating_sub(delta(red))
    };
    Hls { hue: word(turned(hue)), luminance: word(luminance), saturation: word(saturation) }
}

/// RGB から出した色相を一回りの中へ戻す。
const fn turned(hue: i64) -> i64 {
    if hue < 0 {
        hue.saturating_add(HLS_MAX)
    } else if hue > HLS_MAX {
        hue.saturating_sub(HLS_MAX)
    } else {
        hue
    }
}

/// 値の下の 16 ビット (実機が WORD に入れる所)。
fn wrapped(value: i64) -> i64 {
    let [low, high, ..] = value.to_le_bytes();
    i64::from(u16::from_le_bytes([low, high]))
}

fn channel(low: i64, high: i64, hue: i64) -> i64 {
    let hue = wrapped(hue);
    let hue = if hue > HLS_MAX { hue.saturating_sub(HLS_MAX) } else { hue };
    let ramp = |at: i64| low.saturating_add(div(high.saturating_sub(low).saturating_mul(at).saturating_add(HLS_MAX / 12), HLS_MAX / 6));
    if hue < HLS_MAX / 6 {
        ramp(hue)
    } else if hue < HLS_MAX / 2 {
        high
    } else if hue < HLS_MAX * 2 / 3 {
        ramp((HLS_MAX * 2 / 3).saturating_sub(hue))
    } else {
        low
    }
}

/// 色相・明度・彩度の COLORREF。
///
/// # 契約
/// - 後: 上のバイトは 0。彩度 0 は、色相が 160 なら灰色、他は黒。彩度があるときの下の要素と、0 と 255 に掛けた値は下の 16 ビットだけを使う @test(sake-shlwapi-core::color tests::colourless_needs_the_undefined_hue) @test(sake::guests colorhls::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (要素は 1 バイトに丸める)
#[must_use]
pub fn hls_to_rgb(hls: Hls) -> u32 {
    let (hue, luminance, saturation) = (i64::from(hls.hue), i64::from(hls.luminance), i64::from(hls.saturation));
    let byte = |value: i64| value.to_le_bytes()[0];
    if saturation == 0 {
        if hls.hue != UNDEFINED_HUE {
            return 0;
        }
        let grey = byte(div(luminance.saturating_mul(RGB_MAX), HLS_MAX));
        return u32::from_le_bytes([grey, grey, grey, 0]);
    }
    let upper = if luminance <= HLS_MAX / 2 {
        div(luminance.saturating_mul(HLS_MAX.saturating_add(saturation)).saturating_add(HLS_MAX / 2), HLS_MAX)
    } else {
        luminance.saturating_add(saturation).saturating_sub(div(luminance.saturating_mul(saturation).saturating_add(HLS_MAX / 2), HLS_MAX))
    };
    let lower = wrapped(luminance.saturating_mul(2).saturating_sub(upper));
    let scaled = |at: i64| byte(div(wrapped(channel(lower, upper, at).saturating_mul(RGB_MAX).saturating_add(HLS_MAX / 2)), HLS_MAX));
    u32::from_le_bytes([scaled(hue.saturating_add(HLS_MAX / 3)), scaled(hue), scaled(hue.saturating_sub(HLS_MAX / 3)), 0])
}

/// 色の明るさを変える。色相と彩度は保つ。
///
/// # 契約
/// - 後: 量が 0 なら色のまま。他は明度だけを変えた [`hls_to_rgb`]。割合で変えるときは、正なら白の一つ先へ、負なら黒へ、量 / 1000 だけ寄せ、範囲に切り詰めず下の 16 ビットにする。そうでなければ量 / 1000 × [`HLS_MAX`] を足して範囲に切り詰める @test(sake::guests colorhls::the_default_host_matches_windows) @test(sake-shlwapi-core::color tests::no_change_keeps_the_colour)
///
/// 篩型で絞らない: 値はどれでも (16 ビットに回り込む)
#[must_use]
pub fn adjust_luma(colorref: u32, change: Change) -> u32 {
    if change.amount == 0 {
        return colorref;
    }
    let hls = rgb_to_hls(colorref);
    let luminance = i64::from(hls.luminance);
    let amount = i64::from(change.amount);
    let next = if !change.scaled {
        luminance.saturating_add(div(amount.saturating_mul(HLS_MAX), 1000)).clamp(0, HLS_MAX)
    } else if amount > 0 {
        wrapped(div(luminance.saturating_mul(1000_i64.saturating_sub(amount)).saturating_add((HLS_MAX + 1).saturating_mul(amount)), 1000))
    } else {
        wrapped(div(luminance.saturating_mul(amount.saturating_add(1000)), 1000))
    };
    hls_to_rgb(Hls { luminance: word(next), ..hls })
}
