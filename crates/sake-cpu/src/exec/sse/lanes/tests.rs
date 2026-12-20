//! 並べ替え・詰め込み・差の和を、バイトの配列で書いた期待値と比べる。

use super::{mix, shuffle};
use crate::inst::sse::{Lane, Mix, Shuffle};

/// 欄ごとに違う値になる二つの入力 (バイト `i` は `a` が `i * 17 + 3`、`b` が `0xF0 - i * 9`)。
fn inputs() -> ([u8; 16], [u8; 16]) {
    let mut a = [0u8; 16];
    let mut b = [0u8; 16];
    for (i, (x, y)) in (0u8..).zip(a.iter_mut().zip(b.iter_mut())) {
        *x = i.wrapping_mul(17).wrapping_add(3);
        *y = 0xF0 - i * 9;
    }
    (a, b)
}

fn value(bytes: [u8; 16]) -> u128 {
    u128::from_le_bytes(bytes)
}

/// 欄幅 `size` バイトで、`a` と `b` の `start` 番目からの欄を交互に並べたバイト列。
fn interleaved(size: usize, start: usize, a: [u8; 16], b: [u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for index in 0..16 / size / 2 {
        let from = (start + index) * size;
        out[2 * index * size..][..size].copy_from_slice(&a[from..from + size]);
        out[(2 * index + 1) * size..][..size].copy_from_slice(&b[from..from + size]);
    }
    out
}

#[test]
fn unpacks_interleave_the_low_or_high_halves() {
    let (a, b) = inputs();
    for (width, size) in [(Lane::B, 1), (Lane::W, 2), (Lane::D, 4), (Lane::Q, 8)] {
        assert_eq!(mix(Mix::UnpackLow(width), value(a), value(b)), value(interleaved(size, 0, a, b)), "{width:?} 下");
        assert_eq!(mix(Mix::UnpackHigh(width), value(a), value(b)), value(interleaved(size, 16 / size / 2, a, b)), "{width:?} 上");
    }
}

#[test]
fn packs_saturate_each_lane_into_half_the_width() {
    let words = |w: [i16; 8]| value(core::array::from_fn(|i| w[i / 2].to_le_bytes()[i % 2]));
    let a = [0, 1, -1, 127, 128, -128, -129, i16::MAX];
    let b = [i16::MIN, 255, 256, 300, -300, 5, -5, 64];
    let signed: [u8; 16] = core::array::from_fn(|i| {
        let w = if i < 8 { a[i] } else { b[i - 8] };
        w.clamp(-128, 127).to_le_bytes()[0]
    });
    let unsigned: [u8; 16] = core::array::from_fn(|i| {
        let w = if i < 8 { a[i] } else { b[i - 8] };
        w.clamp(0, 255).to_le_bytes()[0]
    });
    assert_eq!(mix(Mix::PackSigned(Lane::W), words(a), words(b)), value(signed));
    assert_eq!(mix(Mix::PackUnsigned, words(a), words(b)), value(unsigned));
    let dwords = |d: [i32; 4]| value(core::array::from_fn(|i| d[i / 4].to_le_bytes()[i % 4]));
    let c = [0, 70_000, -70_000, -2];
    let d = [32_767, 32_768, -32_768, -32_769];
    let narrow: [u8; 16] = core::array::from_fn(|i| {
        let x = if i < 8 { c[i / 2] } else { d[(i - 8) / 2] };
        i16::try_from(x.clamp(-32_768, 32_767)).unwrap().to_le_bytes()[i % 2]
    });
    assert_eq!(mix(Mix::PackSigned(Lane::D), dwords(c), dwords(d)), value(narrow));
}

#[test]
fn sums_of_absolute_differences_cover_each_eight_bytes() {
    let (a, b) = inputs();
    let half = |range: core::ops::Range<usize>| range.map(|i| u128::from(a[i].abs_diff(b[i]))).sum::<u128>();
    assert_eq!(mix(Mix::SumAbsDiff, value(a), value(b)), half(0..8) + (half(8..16) << 64));
}

#[test]
fn shuffles_pick_lanes_by_two_bit_fields() {
    let (a, b) = inputs();
    let dword = |x: [u8; 16], i: usize| -> [u8; 4] { x[i * 4..i * 4 + 4].try_into().unwrap() };
    let word = |x: [u8; 16], i: usize| -> [u8; 2] { x[i * 2..i * 2 + 2].try_into().unwrap() };
    for order in 0u8..=255 {
        let pick = |at: usize| usize::from(order >> (at * 2) & 3);
        let singles: [u8; 16] = core::array::from_fn(|i| dword(if i < 8 { a } else { b }, pick(i / 4))[i % 4]);
        assert_eq!(shuffle(Shuffle::Singles, order, value(a), value(b)), value(singles), "SHUFPS {order:#x}");
        let dwords: [u8; 16] = core::array::from_fn(|i| dword(b, pick(i / 4))[i % 4]);
        assert_eq!(shuffle(Shuffle::Dwords, order, value(a), value(b)), value(dwords), "PSHUFD {order:#x}");
        let low: [u8; 16] = core::array::from_fn(|i| if i < 8 { word(b, pick(i / 2))[i % 2] } else { b[i] });
        assert_eq!(shuffle(Shuffle::LowWords, order, value(a), value(b)), value(low), "PSHUFLW {order:#x}");
        let high: [u8; 16] = core::array::from_fn(|i| if i < 8 { b[i] } else { word(b, 4 + pick((i - 8) / 2))[i % 2] });
        assert_eq!(shuffle(Shuffle::HighWords, order, value(a), value(b)), value(high), "PSHUFHW {order:#x}");
        let doubles: [u8; 16] = core::array::from_fn(|i| {
            if i < 8 { a[usize::from(order & 1) * 8 + i] } else { b[usize::from(order >> 1 & 1) * 8 + i - 8] }
        });
        assert_eq!(shuffle(Shuffle::Doubles, order, value(a), value(b)), value(doubles), "SHUFPD {order:#x}");
    }
}
