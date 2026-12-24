//! 比べ方、ステンシルの書き方、外の座標の扱いの証明。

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
