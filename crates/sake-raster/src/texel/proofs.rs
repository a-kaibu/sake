//! 色と深さを画素にする計算の検査。

use super::shrink::{signed, unsigned};
use crate::division::floor_div;
use super::encode::{Tie, half, ones, sint, stencil, uint, unorm};

/// 単精度で `most` 倍して偶数へ丸めた値と、全ての 0 以上 1 未満の値で同じ。
fn nearest(most: u32, scale: f32) {
    /// 2^23。0 以上で 2^23 より小さい値に足して引くと、偶数への丸めになる。
    const ONES: f32 = 8_388_608.0;
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    let found = unorm(bits, most, Tie::Even);
    if value >= 0.0 && value < 1.0 && bits < 0x8000_0000 {
        let expected = (value * scale + ONES).to_bits() & 0x7F_FFFF;
        assert_eq!(found, expected);
    } else {
        assert_eq!(found, if value >= 1.0 { most } else { 0 });
    }
}

/// 8 ビットの色。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_unorm_is_nearest() {
    nearest(255, 255.0);
}

/// 整数の形の色 `found` は、`bits` の負でない値の小数を捨てた値を `most` (`top`) で止めたもの。
fn whole(bits: u32, found: u32, (most, top): (u16, f32)) {
    let value = f32::from_bits(bits);
    let kept = f32::from(found as u16);
    if bits >= 0x8000_0000 || value.is_nan() {
        assert_eq!(found, 0);
    } else if value >= top {
        assert_eq!(found, u32::from(most));
    } else {
        assert!(found < u32::from(most) && kept <= value && value < kept + 1.0);
    }
}

/// 8 ビットの整数の形の色。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_uint8_truncates() {
    let bits: u32 = kani::any();
    whole(bits, uint(bits, 8), (255, 255.0));
}

/// 16 ビットの整数の形の色。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_uint_truncates() {
    let bits: u32 = kani::any();
    whole(bits, uint(bits, 16), (65535, 65535.0));
}

/// 生の値の塗りつぶしは、欄の幅の下の桁だけを残す。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_raw_keeps_low_bits() {
    let (value, width): (u32, u32) = (kani::any(), kani::any());
    let kept = value & ones(width);
    if width >= 32 {
        assert_eq!(kept, value);
    } else {
        assert!(kept >> width == 0 && (value ^ kept) << (31 - width) << 1 == 0);
        assert_eq!((value ^ kept) >> width, value >> width);
    }
}

/// 符号つきの整数の形の色は、小数を捨てた値を端で止める。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_sint_truncates() {
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    let found = f32::from(sint(bits, 16) as u16 as i16);
    if value.is_nan() {
        assert!(found == 0.0);
    } else if value.abs() < 32767.0 {
        assert!(found.abs() <= value.abs() && value.abs() < found.abs() + 1.0 && found * value >= 0.0);
    } else {
        assert!(found == if value > 0.0 { 32767.0 } else if value > -32768.0 { -32767.0 } else { -32768.0 });
    }
}

/// 半精度の値は、元の値の側の 0 に近い隣。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_half_truncates() {
    let bits: u32 = kani::any();
    let size = bits & 0x7FFF_FFFF;
    let found = half(bits);
    let (sign, kept) = (found & 0x8000, found & 0x7FFF);
    assert_eq!(sign << 16, bits & 0x8000_0000);
    if size > 0x7F80_0000 {
        assert_eq!(kept, 0x7C00 | (((size >> 13) | (size >> 3) | size) & 0x3FF));
    } else if size == 0x7F80_0000 {
        assert_eq!(kept, 0x7C00);
    } else {
        // 半精度の有限の値を単精度に戻し、一つ上の値と元の値を挟む。
        let wide = |half: u32| if half >= 0x400 { f32::from_bits((half << 13) + 0x3800_0000) } else { half as f32 / 16_777_216.0 };
        let value = f32::from_bits(size);
        assert!(kept <= 0x7BFF && wide(kept) <= value);
        assert!(kept == 0x7BFF || value < wide(kept + 1));
    }
}

/// ClearView のステンシルの値は、0 から 255 に止めた最も近い整数。
#[kani::proof]
fn d3d11_stencil_is_nearest() {
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    let found = stencil(bits);
    assert!(found <= 255);
    if value.is_nan() || value <= 0.0 {
        assert_eq!(found, 0);
    } else if value >= 255.0 {
        assert_eq!(found, 255);
    } else {
        let gap = (f64::from(value) - f64::from(found)).abs();
        assert!(gap < 0.5 || (gap == 0.5 && found & 1 == 0));
    }
}

/// 整数の平均は、和を数で割った値の最も近い整数。真ん中なら向きのとおり。
#[kani::proof]
#[kani::unwind(9)]
fn d3d11_unsigned_means() {
    let texels: [u16; 8] = kani::any();
    let count: usize = if kani::any() { 4 } else { 8 };
    let texels = &texels.map(u32::from)[..count];
    let (sum, count) = (texels.iter().sum::<u32>(), count as u32);
    let (up, even) = (unsigned(texels, Tie::Up), unsigned(texels, Tie::Even));
    assert!(up * count <= sum + count / 2 && sum + count / 2 < (up + 1) * count);
    assert!(even == up || (even + 1 == up && even % 2 == 0 && sum == even * count + count / 2));
    assert!(even % 2 == 0 || sum % count != count / 2);
}

/// 符号つきの平均は、和を数で割って小さい方へ丸めた値。
#[kani::proof]
#[kani::unwind(9)]
fn d3d11_signed_means() {
    let texels: [i16; 8] = kani::any();
    let count: usize = if kani::any() { 4 } else { 8 };
    let sum: i32 = texels[..count].iter().map(|texel| i32::from(*texel)).sum();
    let found = signed(&texels.map(|texel| u32::from(texel as u16))[..count], 16);
    assert_eq!(found as u16 as i16, floor_div(sum, count as i32) as i16);
}
