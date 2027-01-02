use proptest::prelude::*;

use super::*;

/// 大きさ `width`×`height` の黒の中央に白を一つ置いた長方形。
fn dot(width: usize, height: usize) -> Area {
    let mut pixels = vec![0xFF00_0000; width.saturating_mul(height)];
    pixels[(height / 2).saturating_mul(width).saturating_add(width / 2)] = 0xFFFF_FFFF;
    Area { pixels, width, rows_down: 1 }
}

#[test]
fn one_white_pixel_spreads_sideways() {
    let mut area = dot(25, 25);
    blur(&mut area, Blur { radius: 2.0_f32.to_bits(), expand: 0 });
    let row: Vec<u32> = area.pixels[12 * 25 + 12..12 * 25 + 15].to_vec();
    assert_eq!(row, [0xFF66_6666, 0xFF3E_3E3E, 0xFF0E_0E0E]);
    assert_eq!(area.pixels[13 * 25 + 12], 0xFF00_0000);
}

proptest! {
    #[test]
    fn a_blur_keeps_the_size(width in 1..40_usize, height in 1..20_usize, radius in 0.0_f32..256.0, expand in 0..2_u32, seed in any::<u32>()) {
        let pixels: Vec<u32> = (0..width.saturating_mul(height)).map(|at| seed.wrapping_mul(u32::try_from(at).unwrap())).collect();
        let mut area = Area { pixels, width, rows_down: height.div_ceil(width) };
        blur(&mut area, Blur { radius: radius.to_bits(), expand });
        prop_assert_eq!(area.pixels.len(), width.saturating_mul(height));
    }
}
