//! 画素の色のバイトの計算: 濃さを掛ける、重ねる、滑らかな切り抜きの縁を混ぜる。
//!
//! 式は Windows 実機のウィンドウの画素 (guest/d2dpaint.golden) の全てに合う。

use sake_save::Save;

use super::image::Pixel;
use crate::real::Real;

#[cfg(kani)]
mod proofs;

/// 一バイトの最も大きい値。
const FULL: Real = Real::of(255.0);
/// 縁の混ぜ方が持つ段の数。
const STEPS: Real = Real::of(256.0);

/// 0 から 1 に収めた数。NaN は 0。
///
/// # 契約
/// - 後: 0 から 1 の数 @kani(d2d_shares)
#[must_use]
pub const fn share(value: Real) -> Real {
    value.larger(Real::ZERO).smaller(Real::ONE)
}

/// 0 から 1 の数 `value` のバイト。
///
/// # 契約
/// - 後: 255 を掛けて最も近い整数 (同じ近さなら偶数) @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[must_use]
pub fn byte(value: Real) -> u8 {
    let [low, ..] = (value * FULL).nearest().clamp(0, 255).to_le_bytes();
    low
}

/// 赤、緑、青、透けの色 `color` に濃さ `opacity` を掛けた画素。
///
/// # 契約
/// - 後: どの値も 0 から 1 に収め、濃さを掛けた透けを三つの色に掛けた画素 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub fn solid(color: [Real; 4], opacity: Real) -> Pixel {
    let [red, green, blue, alpha] = color.map(share);
    let alpha = alpha * share(opacity);
    [byte(blue * alpha), byte(green * alpha), byte(red * alpha), byte(alpha)]
}

/// 掛ける重み (255 が 1)。
#[derive(Clone, Copy, Debug)]
pub struct Level(pub u8);

/// `value` の `level` / 255。
///
/// # 契約
/// - 後: `value` と `level` の積を 255 で割って丸めた数。`level` が 255 なら `value`、0 なら 0 @kani(d2d_bytes_scale)
#[must_use]
pub fn part(value: u8, level: Level) -> u8 {
    let product = u16::from(value).wrapping_mul(u16::from(level.0)).saturating_add(127);
    let [low, _] = product.wrapping_div(255).to_le_bytes();
    low
}

/// 画素 `color` の全てのバイトの `level` / 255。
///
/// # 契約
/// - 後: 四つのバイトの [`part`] @kani(d2d_bytes_scale)
#[must_use]
pub fn scaled(color: Pixel, level: u8) -> Pixel {
    color.map(|value| part(value, Level(level)))
}

/// 画素 `color` の全てのバイトの `level` / 255。256 で割る計算に直した、図形の縁の掛け方。
///
/// # 契約
/// - 後: 積 t に t / 256 と 128 を足して 256 で割った数。`level` が 255 なら元のまま、0 なら 0 @kani(d2d_bytes_soften) @test(sake::guests d2dshape::the_default_host_matches_windows)
#[must_use]
pub fn softened(color: Pixel, level: u8) -> Pixel {
    color.map(|value| {
        let whole = u32::from(value).wrapping_mul(u32::from(level));
        let [_, part, ..] = whole.wrapping_add(whole >> 8).wrapping_add(128).to_le_bytes();
        part
    })
}

/// `below` の上に、透けを掛けた色 `color` を、図形の縁の掛け方で重ねた画素。
///
/// # 契約
/// - 後: `color` に、`below` の (255 - 透け) / 255 ([`softened`]) を足した画素。透けが 255 なら `color` @kani(d2d_bytes_soften) @test(sake::guests d2dshape::the_default_host_matches_windows)
#[must_use]
pub fn laid(color: Pixel, below: Pixel) -> Pixel {
    let [_, _, _, alpha] = color;
    sum(color, softened(below, 255_u8.saturating_sub(alpha)))
}

/// 256 倍の色 `color` に濃さ `opacity` を掛けた画素。
///
/// # 契約
/// - 後: 濃さが 1 なら端数を切り捨てたバイト。他は 128 倍に切り捨てた色へ濃さを掛け、最も近いバイトにした色 @test(sake::guests d2dshape::the_default_host_matches_windows)
#[must_use]
pub fn faded(color: [u32; 4], opacity: Real) -> Pixel {
    color.map(|value| {
        if opacity.equals(Real::ONE) {
            let [_, whole, ..] = value.to_le_bytes();
            return whole;
        }
        byte(Real::from_int((value >> 1).cast_signed()) / (Real::of(128.0) * FULL) * opacity)
    })
}

/// `below` の上に、透けを掛けた色 `color` を重ねた画素。
///
/// # 契約
/// - 後: `color` に、`below` の (255 - 透け) / 255 を足した画素。透けが 255 なら `color` @kani(d2d_bytes_scale)
#[must_use]
pub fn over(color: Pixel, below: Pixel) -> Pixel {
    let [_, _, _, alpha] = color;
    let rest = scaled(below, 255_u8.saturating_sub(alpha));
    sum(color, rest)
}

/// 重ねる代わりの混ぜ方 (D2D1_PRIMITIVE_BLEND の COPY・MIN・ADD・MAX)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Blend {
    /// 覆う割合だけ、色に置き換える。
    Copy,
    /// 下の画素と、色に透けの残りを足した値の、小さい方。
    Min,
    /// 下の画素と色の和。
    Add,
    /// 下の画素と色の大きい方。
    Max,
}

/// 覆う割合 `level` の画素で、透けを掛けた色 `color` を `below` に `blend` で混ぜた画素 (CI の Windows の guest/d2dmodes.golden)。
///
/// # 契約
/// - 後: 混ぜ方ごとの式。割合が 0 なら `below` @test(sake_vector::blend::tests::blends_leave_uncovered_pixels) @test(sake::guests d2dmodes::the_default_host_matches_windows)
#[must_use]
pub fn blended(blend: Blend, (color, level): (Pixel, u8), below: Pixel) -> Pixel {
    let drawn = scaled(color, level);
    let [_, _, _, alpha] = drawn;
    let rest = 255_u8.saturating_sub(alpha);
    match blend {
        Blend::Copy => sum(drawn, scaled(below, 255_u8.saturating_sub(level))),
        Blend::Min => paired(below, drawn.map(|value| value.saturating_add(rest)), u8::min),
        Blend::Add => sum(below, drawn),
        Blend::Max => paired(below, drawn, u8::max),
    }
}

/// 二つの画素の、バイトごとに `of` で選んだ値。
fn paired([a, b, c, d]: Pixel, [e, f, g, h]: Pixel, of: fn(u8, u8) -> u8) -> Pixel {
    [of(a, e), of(b, f), of(c, g), of(d, h)]
}

/// 二つの画素の、バイトごとの和。
const fn sum([a, b, c, d]: Pixel, [e, f, g, h]: Pixel) -> Pixel {
    [a.saturating_add(e), b.saturating_add(f), c.saturating_add(g), d.saturating_add(h)]
}

/// 切り抜きの外の割合が `outside` の縁で、切り抜く前の画素 `below` へ戻した画素 `drawn`。
///
/// # 契約
/// - 後: 割合を 256 段に丸めて、描いた画素の残りと元の画素の割合を別々に丸めて足した画素。割合が 0 なら `drawn` @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[must_use]
pub fn restored(drawn: Pixel, below: Pixel, outside: Real) -> Pixel {
    let outside = Real::from_int((outside * STEPS + Real::HALF).floored()) / STEPS;
    let kept = scaled(drawn, 255_u8.saturating_sub(byte(outside)));
    sum(kept, below.map(|value| byte(Real::from_int(i32::from(value)) / FULL * outside)))
}

#[cfg(test)]
mod tests;
