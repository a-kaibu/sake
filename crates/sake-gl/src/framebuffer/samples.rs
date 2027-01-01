//! 複数の標本: 数の決め方、画素の中の位置、解き方 (guest/gl2msaa、Windows 実機の互換パック)。

use sake_num::{Absent, OrAbsent as _};

use crate::error::GlError;
use crate::number::octet;

/// 標本の数の上限 (GL_MAX_SAMPLES)。
pub const MOST_SAMPLES: u32 = 16;

/// 画素の中心からの、標本の位置 (1/16 画素、右と行の増える向き)。Direct3D の標準の並び。
const PATTERNS: [&[[i8; 2]]; 4] = [
    &[[4, 4], [-4, -4]],
    &[[-2, -6], [6, -2], [-6, 2], [2, 6]],
    &[[1, -3], [-1, 3], [5, 1], [-3, -5], [-5, 5], [-7, -1], [3, 7], [7, -7]],
    &[[1, 1], [-1, -3], [-3, 2], [4, -1], [-5, -2], [2, 5], [5, 3], [3, -5], [-2, 6], [0, -7], [-4, -6], [-6, 4], [-8, 0], [7, -4], [6, 7], [-7, -8]],
];

/// 互換パックが誤りにせず一つの標本にする数 (999 と 1024 は誤り)。
const UNSAMPLED: u32 = 1000;

/// `samples` 個の標本の位置。一つの標本は中心の一つ。
///
/// # 契約
/// - 後: 長さは `samples` (2・4・8・16)、他は中心だけ @test(patterns_have_their_counts)
#[must_use]
pub fn pattern(samples: u32) -> &'static [[i8; 2]] {
    PATTERNS.into_iter().find(|held| u32::try_from(held.len()) == Ok(samples)).absent(Absent::NotFound, &[[0, 0]])
}

/// 頼んだ標本の数から、持つ標本の数。
///
/// # 契約
/// - 拒む: 負は [`GlError::InvalidValue`]、17 以上は [`GlError::InvalidOperation`]
/// - 後: 0 と 1000 は 0 (1000 だけは誤りにならない)、16 までは足りる最も小さい 2・4・8・16 @test(requests_round_up) @test(sake::guests gl2msaa::the_default_host_matches_windows)
pub fn rounded(requested: i32) -> Result<u32, GlError> {
    let requested = u32::try_from(requested).map_err(|_negative| GlError::InvalidValue)?;
    match requested {
        0 | UNSAMPLED => Ok(0),
        1..=MOST_SAMPLES => Ok(requested.max(2).next_power_of_two()),
        _ => Err(GlError::InvalidOperation),
    }
}

/// 標本ごとの色 `planes` の、画素ごとの平均。半分は上へ丸める。
///
/// # 契約
/// - 後: 長さは一つ目の面と同じ @test(resolved_colors_are_means)
#[must_use]
pub fn resolved(planes: &[Vec<[u8; 4]>]) -> Vec<[u8; 4]> {
    let Some(first) = planes.first() else { return Vec::new() };
    let mut count = 0u32;
    for _ in planes {
        count = count.saturating_add(1);
    }
    (0..first.len())
        .map(|at| {
            let mut sums = [0u32; 4];
            for color in planes.iter().filter_map(|plane| plane.get(at)) {
                for (sum, &part) in sums.iter_mut().zip(color) {
                    *sum = sum.saturating_add(u32::from(part));
                }
            }
            sums.map(|sum| {
                let mean = sum.saturating_mul(2).saturating_add(count).checked_div(count.saturating_mul(2));
                octet(mean.absent(Absent::DividedByZero, 0))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{pattern, resolved, rounded};
    use crate::error::GlError;
use crate::number::octet;

    #[test]
    fn patterns_have_their_counts() {
        for samples in [0u32, 2, 4, 8, 16] {
            assert_eq!(pattern(samples).len(), usize::try_from(samples.max(1)).unwrap());
        }
    }

    proptest! {
        #[test]
        fn requests_round_up(requested in prop_oneof![-4i32..40, 996i32..1030]) {
            let found = rounded(requested);
            match requested {
                ..0 => prop_assert_eq!(found, Err(GlError::InvalidValue)),
                0 | 1000 => prop_assert_eq!(found, Ok(0)),
                1..=16 => {
                    let held = found.unwrap();
                    prop_assert!([2, 4, 8, 16].contains(&held) && held >= requested.unsigned_abs());
                }
                _ => prop_assert_eq!(found, Err(GlError::InvalidOperation)),
            }
        }

        #[test]
        fn resolved_colors_are_means(colors in prop::collection::vec(any::<[u8; 4]>(), 1..16)) {
            let planes: Vec<Vec<[u8; 4]>> = colors.iter().map(|&color| vec![color]).collect();
            let [mean] = resolved(&planes)[..] else { panic!("一画素") };
            for (channel, &part) in mean.iter().enumerate() {
                let values = colors.iter().map(|color| color[channel]);
                prop_assert!(values.clone().min().unwrap() <= part && part <= values.max().unwrap());
            }
        }
    }
}
