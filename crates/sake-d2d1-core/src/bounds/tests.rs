use proptest::prelude::*;
use sake_vector::real::Real;

use super::{Source, Units, local};

/// 整数の数の組。
fn reals<const N: usize>(values: [i32; N]) -> [Real; N] {
    values.map(Real::from_int)
}

proptest! {
    /// 整数で数えた範囲と、点の数が 96 の整数倍の範囲が一致する。
    #[test]
    fn local_bounds_follow_the_units(times in 1..5_i32, pixels in any::<bool>(), (wide, high) in (1..64_i32, 1..64_i32), area in any::<[u8; 4]>()) {
        let dense = |side: i32| side.wrapping_mul(times);
        let units = Units { dots: reals([dense(96); 2]), pixels };
        let per = if pixels { 1 } else { times };
        let bitmap = Source::Bitmap { pixels: [wide, high].map(|side| dense(side).cast_unsigned()), scale: reals([times; 2]) };
        let size = if pixels { [dense(wide), dense(high)] } else { [wide, high] };
        prop_assert_eq!(local(&bitmap, units), Some(reals([0, 0, size[0], size[1]])));
        let half = f32::from_bits(0x4f00_0000) / f32::from(u8::try_from(per).unwrap());
        prop_assert_eq!(local(&Source::Flood, units), Some([-half, -half, half, half].map(Real::of)));
        let area = area.map(i32::from);
        let [left, top, right, bottom] = area;
        let cropped = local(&Source::Crop { area, input: [64, 64] }, units);
        let whole = area.iter().all(|edge| edge.rem_euclid(4) == 0) && left < right && top < bottom && right <= 256 && bottom <= 256;
        prop_assert_eq!(cropped, (whole && (pixels || times == 1)).then(|| reals(area.map(|edge| edge.div_euclid(4)))));
        let rects = vec![reals([left, top, right, bottom]), reals([wide.wrapping_neg(), 1, 2, high])];
        let scale = if pixels { times } else { 1 };
        let joined = [left.min(wide.wrapping_neg()), top.min(1), right.max(2), bottom.max(high)].map(|edge| edge.wrapping_mul(scale));
        prop_assert_eq!(local(&Source::Rects(rects), units), Some(reals(joined)));
        prop_assert_eq!(local(&Source::Rects(Vec::new()), units), None);
    }
}
