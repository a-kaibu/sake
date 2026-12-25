//! 並べ替え・詰め込み・差の和を、バイトの配列で書いた期待値と比べる。

use super::{Span, mix, shuffle};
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

/// 幅 `span` のレジスタのバイト数。
const fn span_bytes(span: Span) -> usize {
    match span {
        Span::Mm => 8,
        Span::Xmm => 16,
    }
}

/// `bytes` の先頭 `n` バイトだけを残した値 (MM の値は上の 64 ビットが 0)。
fn first(n: usize, bytes: [u8; 16]) -> [u8; 16] {
    core::array::from_fn(|i| if i < n { bytes[i] } else { 0 })
}

/// 幅 `n` バイトのレジスタの欄幅 `size` バイトで、`a` と `b` の `start` 番目からの欄を交互に並べたバイト列。
fn interleaved(n: usize, size: usize, start: usize, a: [u8; 16], b: [u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for index in 0..n / size / 2 {
        let from = (start + index) * size;
        out[2 * index * size..][..size].copy_from_slice(&a[from..from + size]);
        out[(2 * index + 1) * size..][..size].copy_from_slice(&b[from..from + size]);
    }
    out
}

#[test]
fn unpacks_interleave_the_low_or_high_halves() {
    for span in [Span::Mm, Span::Xmm] {
        let n = span_bytes(span);
        let (a, b) = inputs();
        let (a, b) = (first(n, a), first(n, b));
        let widths: &[(Lane, usize)] = if span == Span::Mm { &[(Lane::B, 1), (Lane::W, 2), (Lane::D, 4)] } else { &[(Lane::B, 1), (Lane::W, 2), (Lane::D, 4), (Lane::Q, 8)] };
        for &(width, size) in widths {
            assert_eq!(mix(Mix::UnpackLow(width), span, value(a), value(b)), value(interleaved(n, size, 0, a, b)), "{span:?} {width:?} 下");
            assert_eq!(mix(Mix::UnpackHigh(width), span, value(a), value(b)), value(interleaved(n, size, n / size / 2, a, b)), "{span:?} {width:?} 上");
        }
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
    assert_eq!(mix(Mix::PackSigned(Lane::W), Span::Xmm, words(a), words(b)), value(signed));
    assert_eq!(mix(Mix::PackUnsigned, Span::Xmm, words(a), words(b)), value(unsigned));
    // MM: 一つ目の 4 語を下の 4 バイトへ、二つ目の 4 語を上の 4 バイトへ。
    let low = |w: [i16; 8]| words(core::array::from_fn(|i| if i < 4 { w[i] } else { 0 }));
    let mm = |clamp: fn(i16) -> u8| value(core::array::from_fn(|i| if i < 4 { clamp(a[i]) } else if i < 8 { clamp(b[i - 4]) } else { 0 }));
    assert_eq!(mix(Mix::PackSigned(Lane::W), Span::Mm, low(a), low(b)), mm(|w| w.clamp(-128, 127).to_le_bytes()[0]));
    assert_eq!(mix(Mix::PackUnsigned, Span::Mm, low(a), low(b)), mm(|w| w.clamp(0, 255).to_le_bytes()[0]));
    let dwords = |d: [i32; 4]| value(core::array::from_fn(|i| d[i / 4].to_le_bytes()[i % 4]));
    let c = [0, 70_000, -70_000, -2];
    let d = [32_767, 32_768, -32_768, -32_769];
    let narrow: [u8; 16] = core::array::from_fn(|i| {
        let x = if i < 8 { c[i / 2] } else { d[(i - 8) / 2] };
        i16::try_from(x.clamp(-32_768, 32_767)).unwrap().to_le_bytes()[i % 2]
    });
    assert_eq!(mix(Mix::PackSigned(Lane::D), Span::Xmm, dwords(c), dwords(d)), value(narrow));
    let mm: [u8; 16] = core::array::from_fn(|i| {
        let x = match i {
            0..4 => c[i / 2],
            4..8 => d[(i - 4) / 2],
            _ => return 0,
        };
        i16::try_from(x.clamp(-32_768, 32_767)).unwrap().to_le_bytes()[i % 2]
    });
    let low = |d: [i32; 4]| dwords([d[0], d[1], 0, 0]);
    assert_eq!(mix(Mix::PackSigned(Lane::D), Span::Mm, low(c), low(d)), value(mm));
}

#[test]
fn sums_of_absolute_differences_cover_each_eight_bytes() {
    let (a, b) = inputs();
    let half = |range: core::ops::Range<usize>| range.map(|i| u128::from(a[i].abs_diff(b[i]))).sum::<u128>();
    assert_eq!(mix(Mix::SumAbsDiff, Span::Xmm, value(a), value(b)), half(0..8) + (half(8..16) << 64));
    assert_eq!(mix(Mix::SumAbsDiff, Span::Mm, value(first(8, a)), value(first(8, b))), half(0..8));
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
