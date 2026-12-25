//! Direct3D 11 の数と番号の計算の検査。呼び出しとメモリの転送は除く。

use super::constants::fits;
use super::device::{Accepted, accepted, known_level};
use super::features::answer;
use super::raster::{scissor, viewport};
use super::query;

/// 受ける旗は実機の受けた五つの組だけで、拒む旗は一つだけ立っている。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_creation_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Some(Accepted::Made) => assert_eq!(flags & !0x1A9, 0),
        Some(Accepted::Refused(code)) => assert!(flags.is_power_of_two() && code & 0x8000_0000 != 0),
        None => assert!(flags & !0x1A9 != 0),
    }
}

/// 段の番号は、上の桁 9 から 11 と、下の桁の実在する組。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_feature_levels() {
    let level: u32 = kani::any();
    let (major, minor) = (level >> 12, (level >> 8) & 0xF);
    let named = match major {
        9 => minor >= 1 && minor <= 3,
        10 | 11 => minor <= 1,
        _ => false,
    };
    assert_eq!(known_level(level), named && level & 0xFF == 0);
}

/// 答えは、大きさが答えの語の数に合うときだけある (OPTIONS2 は一語長くてもよい)。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_feature_sizes() {
    let (feature, size): (u32, u32) = kani::any();
    if let Some((words, longer)) = answer(feature, size) {
        assert!(feature < 21 && !words.is_empty());
        assert_eq!(size, (words.len() as u32 + u32::from(longer)) * 4);
        assert!(!longer || feature == 14);
    }
}

/// 問い合わせの大きさは、あれば GetData の 4 の倍数の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_query_sizes() {
    let kind: u32 = kani::any();
    match query::size(kind) {
        Some(size) => assert!(kind < 16 && size % 4 == 0 && size >= 4 && size <= 88),
        None => assert!(kind >= 16),
    }
}

/// 受けた範囲は、寸法が負でなく、深さが 0 から 1 の昇順。
#[kani::proof]
#[kani::unwind(7)]
fn d3d11_viewports() {
    let words: [u32; 6] = kani::any();
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    match viewport(words) {
        Some(true) => assert!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite()),
        Some(false) => assert!(!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite())),
        None => assert!(left.abs() > 32_769.0 || top.abs() > 32_769.0 || width.abs() > 32_769.0 || height.abs() > 32_769.0),
    }
}

/// 受けた矩形の幅と高さは負でない。
#[kani::proof]
#[kani::unwind(5)]
fn d3d11_scissors() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let words = [left, top, right, bottom].map(i32::cast_unsigned);
    let (width, height) = (i64::from(right) - i64::from(left), i64::from(bottom) - i64::from(top));
    assert_eq!(scissor(words), width >= 0 && height >= 0);
}

/// 受けた範囲は 16 個の組に揃い、シェーダの読める数を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_constant_ranges() {
    let [first, count]: [u32; 2] = kani::any();
    let aligned = first & 0xF == 0 && count & 0xF == 0;
    assert_eq!(fits([first, count]), aligned && u64::from(count) * 16 <= 0x1_0000);
}

