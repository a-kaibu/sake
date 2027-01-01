//! 周りの画素を見るエフェクトの SetValue。

use sake_vector::effect::neighborhood::{Convolve, Neighborhood};
use sake_vector::real::Real;
use sake_winapi::args::Capacity;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::values::{sized, switch, unmeasured};

/// 膨張と収縮の窓の長さ (1 から 100)。
fn length(guest: &mut Guest<'_>, value: (Va, Capacity)) -> Result<u32, Halt> {
    let [length] = sized::<1>(guest, value)?;
    (1..=100).contains(&length).then_some(length).ok_or_else(unmeasured)
}

/// `held` の `index` 番の値を番地の値にしたもの。
///
/// # 契約
/// - 拒む: 無い番号、大きさの違う値、3x3 でない重み、有限でない数、0 の割る数、0 でない足す数、出力を収める指定、1 から 100 の外の窓
/// - 後: 指した値だけを変える @test(sake_d2d1_core::effects::tests::neighbor_values_are_checked) @test(sake::guests d2dkernel::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、読めないメモリ。
pub(super) fn changed(guest: &mut Guest<'_>, held: Neighborhood, index: u32, value: (Va, Capacity)) -> Result<Neighborhood, Halt> {
    match held {
        Neighborhood::Morphology { mut dilate, size: [mut across, mut down] } => {
            match index {
                0 => dilate = switch(guest, value)?,
                1 => across = length(guest, value)?,
                2 => down = length(guest, value)?,
                _ => return Err(unmeasured()),
            }
            Ok(Neighborhood::Morphology { dilate, size: [across, down] })
        }
        Neighborhood::Convolve(mut convolve) => {
            match index {
                4 => convolve.weights = weights(guest, value)?,
                5 => {
                    let [bits] = sized::<1>(guest, value)?;
                    let divisor = Real::from_bits(bits);
                    convolve = Convolve { divisor: Some(divisor).filter(|held| held.is_finite() && !held.is_zero()).ok_or_else(unmeasured)?, ..convolve };
                }
                6 => {
                    let [bits] = sized::<1>(guest, value)?;
                    if !Real::from_bits(bits).is_zero() {
                        return Err(unmeasured());
                    }
                }
                8 => convolve.keep_alpha = switch(guest, value)?,
                9 => convolve.hard = switch(guest, value)?,
                _ => return Err(unmeasured()),
            }
            Ok(Neighborhood::Convolve(convolve))
        }
    }
}

/// 番地の 9 個の有限の重み。
fn weights(guest: &mut Guest<'_>, value: (Va, Capacity)) -> Result<[Real; 9], Halt> {
    let weights = sized::<9>(guest, value)?.map(Real::from_bits);
    weights.iter().all(|held| held.is_finite()).then_some(weights).ok_or_else(unmeasured)
}
