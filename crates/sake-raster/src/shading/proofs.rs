//! 比べ方、ステンシルの書き方、外の座標の扱い、狭い形への丸めの証明。

use super::narrow::{Tie, half, unorm};
use super::output::{Compare, Keep};
use super::texture::Reach;

/// 番号は、小さい (1)・等しい (2)・大きい (4) の、真になる組に 1 を足したもの。任意の番号と任意の単精度の値 (NaN はどれでもない)。
#[kani::proof]
#[kani::unwind(1)]
fn shading_compares() {
    let word: u32 = kani::any();
    let Some(compare) = Compare::of(word) else {
        assert!(!(1..=8).contains(&word));
        return;
    };
    let (new, old): (f32, f32) = kani::any();
    let wanted = word - 1;
    let met = u32::from(new < old) | (u32::from(new == old) << 1) | (u32::from(new > old) << 2);
    let unordered = new.is_nan() || old.is_nan();
    let expected = if unordered { compare == Compare::Always || compare == Compare::Unequal } else { wanted & met != 0 };
    assert_eq!(compare.holds(new, old), expected);
}

/// 書き方は D3D11_STENCIL_OP の式どおり。任意の番号と任意の 8 ビットの値。
#[kani::proof]
#[kani::unwind(1)]
fn shading_stencils() {
    let word: u32 = kani::any();
    let Some(keep) = Keep::of(word) else {
        assert!(!(1..=8).contains(&word));
        return;
    };
    let (old, reference): (u8, u8) = kani::any();
    let wide = i32::from(old);
    let expected = match word {
        1 => wide,
        2 => 0,
        3 => i32::from(reference),
        4 => (wide + 1).min(255),
        5 => (wide - 1).max(0),
        6 => 255 - wide,
        7 => (wide + 1) & 255,
        _ => (wide - 1) & 255,
    };
    assert_eq!(i32::from(keep.apply(old, reference)), expected);
}

/// 答えは並びの内にあり、内の番号は変わらず、繰り返しと折り返しは整数の剰余の式と同じ。任意の 32 ビットの番号と、長さ 1・3・1024・16384。
#[kani::proof]
#[kani::unwind(5)]
fn shading_reach_stays_inside() {
    let word: u32 = kani::any();
    let Some(reach) = Reach::of(word) else {
        assert!(!(1..=5).contains(&word));
        return;
    };
    let index: i32 = kani::any();
    for len in [1u16, 3, 1024, 16384] {
        let (at, size) = (i64::from(index), i64::from(len));
        let inside = (0..size).contains(&at);
        let expected = match word {
            1 => Some(at.rem_euclid(size)),
            2 => {
                let turn = at.rem_euclid(2 * size);
                Some(if turn < size { turn } else { 2 * size - 1 - turn })
            }
            3 => Some(at.clamp(0, size - 1)),
            4 => inside.then_some(at),
            _ => Some((if at < 0 { -1 - at } else { at }).min(size - 1)),
        };
        assert_eq!(reach.index(index, len).map(i64::from), expected);
    }
}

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
fn shading_unorm_is_nearest() {
    nearest(255, 255.0);
}

/// 半精度の値は、元の値の側の 0 に近い隣。
#[kani::proof]
#[kani::unwind(1)]
fn shading_half_truncates() {
    let bits: u32 = kani::any();
    let size = bits & 0x7FFF_FFFF;
    let found = half(bits);
    let (sign, kept) = (found & 0x8000, found & 0x7FFF);
    assert_eq!(sign << 16, bits & 0x8000_0000);
    if size > 0x7F80_0000 {
        assert_eq!(kept, 0x7E00 | ((size >> 13) & 0x3FF));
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
