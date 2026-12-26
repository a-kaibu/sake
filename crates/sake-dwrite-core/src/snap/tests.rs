//! 期待する値は Windows 実機 (guest/dwruled.golden・dwdraw.golden) の出力から写した。

use super::Grid;
use proptest::prelude::*;

/// 下線のずれは画素に揃い、小さい字で 0 に丸まるときは一画素になる (guest/dwruled.golden の small)。
#[test]
fn underlines_stay_below_the_baseline() {
    let at = |pixels: f32, depth: f32| Grid { pixels: pixels.to_bits(), matrix: [1.0, 0.0, 0.0, 1.0, 0.5, 0.25].map(f32::to_bits) }.sunk(depth);
    assert_eq!([at(1.0, 0.133), at(1.0, 0.465), at(1.0, 1.0625), at(1.0, 1.59), at(2.0, 0.1)], [1.0, 1.0, 1.0, 2.0, 0.5]);
    assert_eq!([at(1.0, 0.0), at(0.0, 0.133)], [0.0, 0.133]);
}

/// 基線は、軸に沿う変換なら写した先の画素の境に揃い、他の変換と 0 より大きくない倍率では動かない (guest/dwdraw.golden の scaled と moved)。
#[test]
fn baselines_land_on_whole_pixels() {
    let line = f32::from_bits(0x4137_1333);
    let at = |pixels: f32, matrix: [f32; 6]| Grid { pixels: pixels.to_bits(), matrix: matrix.map(f32::to_bits) }.snapped(line).to_bits();
    let plain = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    assert_eq!([1.0, 1.25, 2.0, 0.0, -1.0, f32::NAN].map(|pixels| at(pixels, plain)), [0x4130_0000, 0x4133_3333, 0x4138_0000, 0x4137_1333, 0x4137_1333, 0x4137_1333]);
    assert_eq!(at(1.0, [1.0, 0.0, 0.0, 1.0, 0.25, 0.3]), 0x413B_3333);
    assert_eq!(at(1.0, [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]), 0x4138_0000);
    assert_eq!(at(1.0, [0.0, 1.0, -1.0, 0.0, 0.0, 0.3]), 0x4130_0000);
    assert_eq!(at(1.0, [1.0, 0.5, 0.0, 1.0, 0.0, 0.0]), 0x4137_1333);
    assert_eq!(at(1.0, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]), 0x4137_1333);
    assert_eq!(at(1.0, [1.0, 0.0, 0.0, -1.0, 0.0, 0.3]), 0x4134_CCCD);
    assert_eq!(at(1.0, [1.0, 0.0, f32::from_bits(0x3300_0000), 1.0, 0.0, 0.0]), 0x4130_0000);
    let halves = [14.5, 15.5, -0.5, -1.5, -2.5].map(|y: f32| Grid { pixels: 1f32.to_bits(), matrix: plain.map(f32::to_bits) }.snapped(y));
    assert_eq!(halves, [15.0, 16.0, 0.0, -1.0, -2.0]);
    assert_eq!(Grid { pixels: 1.25_f32.to_bits(), matrix: plain.map(f32::to_bits) }.snapped(16.4).to_bits(), 0x4186_6667);
}

/// ずらしの無い、拡大しない変換の、`pixels` 画素の並び。
fn plain(pixels: f32) -> Grid {
    Grid { pixels: pixels.to_bits(), matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0].map(f32::to_bits) }
}

proptest! {
    /// 揃えた基線は画素の境にあり、元の位置から半画素より遠くない。
    #[test]
    fn a_snapped_baseline_is_the_nearest_pixel_edge(eighths in -80_000..80_000_i32, pixels in prop_oneof![Just(1.0_f32), Just(2.0), Just(4.0)]) {
        let y = f32::from(i16::try_from(eighths / 8).unwrap_or_default()) + f32::from(i16::try_from(eighths % 8).unwrap_or_default()) / 8.0;
        let snapped = plain(pixels).snapped(y);
        prop_assert_eq!((snapped * pixels).fract(), 0.0);
        prop_assert!((snapped - y).abs() <= 0.5 / pixels);
    }

    /// 下への 0 より大きいずれは、揃えても 0 より大きい画素の数。
    #[test]
    fn an_offset_below_stays_below(eighths in 1..800_u16, pixels in prop_oneof![Just(1.0_f32), Just(2.0), Just(4.0)]) {
        let sunk = plain(pixels).sunk(f32::from(eighths) / 8.0);
        prop_assert!(sunk > 0.0);
        prop_assert_eq!((sunk * pixels).fract(), 0.0);
    }
}
