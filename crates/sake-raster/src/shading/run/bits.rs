//! シェーダー模型 5 の、一つの語のビットを扱う命令。
//!
//! CI の Windows の描画装置の規則 (guest/d3d11sm5.golden)。単精度から半精度へは 0 へ向けて丸め、有限の大きすぎる値は有限の一番大きい値に、
//! 非数は符号を残して仮数を全て 1 にする。

/// `firstbit_hi`・`firstbit_lo`・`firstbit_shi` の、当たるビットが無い答え。
const NONE: u32 = u32::MAX;

/// 単精度の語 `word` を半精度にした語 (上の 16 ビットは 0)。
///
/// # 契約
/// - 後: 冒頭の規則の値 @test(halves_round_toward_zero) @test(sake::guests d3d11sm5::the_default_host_matches_windows)
pub(super) const fn to_half(word: u32) -> u32 {
    let sign = (word >> 16) & 0x8000;
    let size = word & 0x7FFF_FFFF;
    let made = if size > 0x7F80_0000 {
        0x7FFF
    } else if size == 0x7F80_0000 {
        0x7C00
    } else if size >= 0x4780_0000 {
        // 65536 以上の有限の値。
        0x7BFF
    } else if size >= 0x3880_0000 {
        // 正規化数は指数の偏りの差 112 を引いて、仮数の下の 13 ビットを捨てる。
        (size >> 13).saturating_sub(112 << 10)
    } else if size >= 0x3380_0000 {
        // 半精度の非正規化数は 2^-24 が一つ分。指数に応じて仮数を右へずらす。
        ((size & 0x007F_FFFF) | 0x0080_0000) >> 126_u32.saturating_sub(size >> 23)
    } else {
        0
    };
    sign | made
}

/// 上から数えた、最初の 1 のビットの位置。
///
/// # 契約
/// - 後: 最上位を 0 とする位置。0 なら全て 1 の語 @test(bit_places_count_from_their_ends)
pub(super) const fn first_high(word: u32) -> u32 {
    if word == 0 { NONE } else { word.leading_zeros() }
}

/// 下から数えた、最初の 1 のビットの位置。
///
/// # 契約
/// - 後: 最下位を 0 とする位置。0 なら全て 1 の語 @test(bit_places_count_from_their_ends)
pub(super) const fn first_low(word: u32) -> u32 {
    if word == 0 { NONE } else { word.trailing_zeros() }
}

/// 符号の付いた語の、上から数えた、符号と違う最初のビットの位置。
///
/// # 契約
/// - 後: 負なら最初の 0、そうでなければ最初の 1 の位置。0 と -1 は全て 1 の語 @test(bit_places_count_from_their_ends)
pub(super) const fn first_high_signed(word: u32) -> u32 {
    first_high(if word.cast_signed() < 0 { !word } else { word })
}

/// ubfe・ibfe の、幅 `width`・位置 `offset` (どちらも下の 5 ビット) を取り出す左と右のずらしの数。右の数を上の 8 ビット目から置く。
/// 幅が 0 なら、左に 32 ずらす印。
///
/// # 契約
/// - 後: D3D11 の機能の仕様の式のずらし @test(a_field_is_cut_out)
pub(super) const fn extract_shifts(width: u32, offset: u32) -> u32 {
    let (width, offset) = (width & 31, offset & 31);
    let (left, right) = if width == 0 {
        (32, 0)
    } else if width.saturating_add(offset) < 32 {
        (32_u32.saturating_sub(width).saturating_sub(offset), 32_u32.saturating_sub(width))
    } else {
        (0, offset)
    };
    left | right << 8
}

/// [`extract_shifts`] のずらしで `value` のビットを取り出した語。
///
/// # 契約
/// - 後: 幅が 0 なら 0、他は取り出したビット (`signed` なら一番上のビットで伸ばす) @test(a_field_is_cut_out)
pub(super) const fn extract(signed: bool, value: u32, shifts: u32) -> u32 {
    let (left, right) = (shifts & 0xFF, shifts >> 8);
    if left >= 32 {
        0
    } else if signed {
        value.wrapping_shl(left).cast_signed().wrapping_shr(right).cast_unsigned()
    } else {
        value.wrapping_shl(left).wrapping_shr(right)
    }
}

#[cfg(test)]
mod tests {
    use super::{extract, extract_shifts, first_high, first_high_signed, first_low, to_half};
    use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

    proptest! {
        /// 半精度の値は、元の値より 0 から遠くならず、次の半精度の値は元の値を超える。
        #[test]
        fn halves_round_toward_zero(value in -65504.0f32..65504.0) {
            // 半精度の語の大きさ。指数の欄は単精度の指数の欄へ移せる (非正規化数は 2^-24 が一つ分)。
            let half = |bits: u32| {
                let (power, rest) = ((bits >> 10) & 31, bits & 0x3FF);
                let one = |power: u32| f64::from(f32::from_bits(power << 23));
                if power == 0 { f64::from(rest) * one(103) } else { f64::from(rest.saturating_add(1024)) * one(power.saturating_add(102)) }
            };
            let made = to_half(value.to_bits());
            let size = f64::from(value.abs());
            prop_assert_eq!(made >> 15 == 1, value.is_sign_negative());
            prop_assert!(half(made & 0x7FFF) <= size && half((made & 0x7FFF).saturating_add(1)) > size);
        }

        #[test]
        fn a_field_is_cut_out(value in any::<u32>(), width in 1u32..32, offset in 0u32..32) {
            let found = extract(false, value, extract_shifts(width, offset));
            let field = (u64::from(value) >> offset) & 1u64.wrapping_shl(width).wrapping_sub(1);
            prop_assert_eq!(u64::from(found), field);
            let signed = extract(true, value, extract_shifts(width, offset)).cast_signed();
            let unused = 32_u32.saturating_sub(width.min(32_u32.saturating_sub(offset)));
            prop_assert_eq!(signed, found.wrapping_shl(unused).cast_signed().wrapping_shr(unused));
            prop_assert_eq!(extract(false, value, extract_shifts(0, offset)), 0);
        }

        #[test]
        fn bit_places_count_from_their_ends(word in any::<u32>(), at in 0u32..32) {
            let only = 1u32.wrapping_shl(at);
            prop_assert_eq!(first_high(only), 31_u32.saturating_sub(at));
            prop_assert_eq!(first_low(only), at);
            prop_assert_eq!(first_high_signed(word), first_high_signed(!word));
            prop_assert_eq!(first_high(0), u32::MAX);
        }
    }
}
