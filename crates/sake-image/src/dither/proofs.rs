//! ディザの Kani の証明。

use super::pattern::{Cube, Pattern, packed_offset};
use super::{Dither, apart, clear_below, corrected, shares, sum};
use crate::palette::Predefined;

/// 模様を一つ選ぶ。
fn any_pattern() -> Pattern {
    let kind: u32 = kani::any();
    kani::assume(kind >= 1 && kind <= 7);
    let Some(Dither::Ordered(pattern)) = Dither::of(kind) else { panic!("1 から 7 は並べるディザ") };
    pattern
}

/// ディザの値は 0 から 8 で、1 から 7 だけが模様を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn dither_types_are_numbered() {
    let value: u32 = kani::any();
    match Dither::of(value) {
        Some(Dither::None) => assert!(value == 0),
        Some(Dither::Ordered(_)) => assert!(value >= 1 && value <= 7),
        Some(Dither::Spread) => assert!(value == 8),
        None => assert!(value > 8),
    }
}

/// 整数の百分率のしきい値は、255 倍の百分の一の四捨五入になる。0 から 100 の外と、数でない値は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn thresholds_round_to_bytes() {
    let percent: u8 = kani::any();
    kani::assume(percent <= 100);
    let shown = u32::from(clear_below(f64::from(percent)).unwrap());
    assert!((shown * 100).abs_diff(u32::from(percent) * 255) * 2 <= 100);
    assert!((shown == 0) == (percent == 0));
    let outside: f64 = kani::any();
    kani::assume(!(0.0..=100.0).contains(&outside));
    assert_eq!(clear_below(outside), None);
}

/// 四つに分けた誤差の和は、誤差の 16 倍。
#[kani::proof]
#[kani::unwind(4)]
fn errors_are_handed_on_whole() {
    let error: [i16; 3] = kani::any();
    let error = error.map(i32::from);
    let [ahead, behind, under, far] = shares(error);
    let ([red, green, blue], [r, g, b]) = (sum(sum(ahead, behind), sum(under, far)), error);
    assert!(red == r * 16 && green == g * 16 && blue == b * 16);
}

/// 誤差を足した値は 1 バイトに収まり、誤差が無ければ変わらない。差は選んだ値へ足すと元に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn corrected_values_stay_bytes() {
    let (value, chosen, error): (u8, u8, i32) = kani::any();
    kani::assume(error.unsigned_abs() <= 255 * 64);
    let shown = i32::from(corrected(value, error));
    assert!(shown == (i32::from(value) + error.div_euclid(16)).clamp(0, 255));
    assert!(corrected(value, 0) == value);
    assert!(i32::from(chosen) + apart(value, chosen) == i32::from(value));
}

/// どの位置の順位も 1 から順位の数まで。模様は 16 おきに繰り返す。
#[kani::proof]
#[kani::unwind(5)]
fn patterns_rank_from_one() {
    let pattern = any_pattern();
    let (x, y): (u32, u32) = kani::any();
    let rank = pattern.rank(x, y);
    assert!(rank >= 1 && rank <= pattern.ranks());
    assert!(rank == pattern.rank(x & 15, y & 15));
}

/// ハーフトーンのパレットを一つ選ぶ。
fn any_cube() -> (Cube, Predefined) {
    let kinds = [
        Predefined::Halftone8,
        Predefined::Halftone27,
        Predefined::Halftone64,
        Predefined::Halftone125,
        Predefined::Halftone216,
        Predefined::Halftone252,
        Predefined::Halftone256,
    ];
    let at: usize = kani::any();
    kani::assume(at < kinds.len());
    let Some(cube) = Cube::of(kinds[at]) else { panic!("ハーフトーンには段がある") };
    (cube, kinds[at])
}

/// 灰色の画素では、三原色の段は値を挟む二つの段のどちらか。
#[kani::proof]
#[kani::unwind(5)]
fn cube_levels_surround_the_value() {
    let pattern = any_pattern();
    let (rank, levels, slope): (u32, u32, u32) = kani::any();
    let value: u8 = kani::any();
    kani::assume(rank >= 1 && rank <= pattern.ranks() && levels >= 2 && levels <= 8 && slope <= 7);
    let steps = levels - 1;
    let level = super::pattern::chosen(pattern, rank, levels, slope, value);
    assert!(level <= steps);
    assert!((level * 255).abs_diff(u32::from(value) * steps) < 255);
}

/// 番目はパレットの三原色の段の中にある。白黒と灰色のパレットには段が無い。
#[kani::proof]
#[kani::unwind(5)]
fn cube_indices_fit() {
    let (cube, kind) = any_cube();
    let Some((red, green, blue)) = kind.cube() else { panic!("ハーフトーンには段がある") };
    let (x, y): (u8, u8) = kani::any();
    let index = cube.index(Pattern::Spiral4, u32::from(x), u32::from(y), kani::any());
    assert!(u32::from(index) < red * green * blue);
    assert!(Cube::of(Predefined::BlackWhite).is_none() && Cube::of(Predefined::Gray256).is_none());
}

/// 足す値は落とす 3 ビット (緑が 6 ビットなら 2 ビット) に収まり、透明度は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn packed_offsets_are_below_a_step() {
    let (pixel, wide): ([u8; 4], bool) = kani::any();
    let shown = packed_offset(pixel, kani::any(), kani::any(), wide);
    assert!(shown[0] - pixel[0] < 8 && shown[2] - pixel[2] < 8);
    assert!(shown[1] - pixel[1] < if wide { 4 } else { 8 });
    assert!(shown[3] == pixel[3]);
}
