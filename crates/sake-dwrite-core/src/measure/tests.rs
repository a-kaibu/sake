use super::{Sizing, Unsnapped, gdi_metrics, stretched};
use proptest::prelude::*;

proptest! {
    /// NaN を含む行列は拒み、有限の行列の縦の倍率は下の行の長さ。
    #[test]
    fn the_stretch_is_the_length_of_the_lower_row(words in proptest::array::uniform6(-64..64_i16), at in 0..6_usize) {
        let mut matrix = words.map(|word| (f32::from(word) / 8.0).to_bits());
        let [_, _, x, y, ..] = words.map(|word| f32::from(word) / 8.0);
        prop_assert_eq!(stretched(matrix), Some((x * x + y * y).sqrt()));
        if let Some(word) = matrix.get_mut(at) {
            *word = f32::NAN.to_bits();
        }
        prop_assert_eq!(stretched(matrix), None);
    }

    /// 大きさが em の単位の数なら、寸法は変わらない。0 より大きくない大きさや比は拒む。
    #[test]
    fn metrics_at_the_design_size_stay(metrics in proptest::array::uniform10(0..16_000_u16), unit in 1..8192_u16) {
        let mut metrics = metrics;
        metrics[0] = unit;
        let one = 1.0_f32.to_bits();
        prop_assert_eq!(gdi_metrics(metrics, Sizing { em: f32::from(unit).to_bits(), ratio: one }, 1.0, None), Ok(metrics));
        prop_assert_eq!(gdi_metrics(metrics, Sizing { em: 0, ratio: one }, 1.0, None), Err(Unsnapped::Sizing));
        prop_assert_eq!(gdi_metrics(metrics, Sizing { em: one, ratio: (-1.0_f32).to_bits() }, 1.0, None), Err(Unsnapped::Sizing));
    }
}
