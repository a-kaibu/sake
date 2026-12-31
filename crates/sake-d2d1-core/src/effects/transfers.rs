//! 色と透けを関数で移すエフェクトの SetValue。値は赤、緑、青、透けの順に並ぶ。

use sake_vector::effect::transfer::{Curve, Line, STEPS, Steps, Transfer};
use sake_vector::real::Real;
use sake_winapi::args::Capacity;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::values::{sized, switch, unmeasured};
use crate::drawing::words;

/// 番地 `data` の有限の数。
fn number(guest: &mut Guest<'_>, value: (Va, Capacity)) -> Result<Real, Halt> {
    let [bits] = sized::<1>(guest, value)?;
    let number = Real::from_bits(bits);
    number.is_finite().then_some(number).ok_or_else(unmeasured)
}

/// 番地 `data` の変換表。
fn table(guest: &mut Guest<'_>, (data, size): (Va, Capacity)) -> Result<Steps, Halt> {
    let mut values = [Real::ZERO; STEPS];
    let mut len = 0u32;
    for (held, at) in values.iter_mut().zip((0..size.0).step_by(4)) {
        let [bits] = words::<1>(guest, data.wrapping_add(at))?;
        *held = Real::from_bits(bits);
        len = len.saturating_add(1);
    }
    (len >= 1 && len.checked_mul(4) == Some(size.0) && values.iter().all(|held| held.is_finite())).then_some(Steps { len, values }).ok_or_else(unmeasured)
}

/// 透けの関数の値は、透けを負にしないものだけを描く。
fn kept(alpha: bool, number: Real) -> Result<Real, Halt> {
    (!alpha || Real::ZERO.at_most(number)).then_some(number).ok_or_else(unmeasured)
}

/// `transfer` の `index` 番の値を番地の値にしたもの。
///
/// # 契約
/// - 拒む: 無い番号、出力を収める指定、大きさの違う値、有限でない数、負になる透けの関数、0 以下の指数、長すぎる表、測っていない無効の指定
/// - 後: 指した色の値だけを変える @test(sake_d2d1_core::effects::tests::transfer_values_are_checked) @test(sake::guests d2dtransfer::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、読めないメモリ。
pub(super) fn changed(guest: &mut Guest<'_>, transfer: Transfer, index: u32, value: (Va, Capacity)) -> Result<Transfer, Halt> {
    match transfer {
        Transfer::Linear(mut lines) => {
            let channel = index / 3;
            let alpha = channel == 3;
            let line: &mut Line = picked(&mut lines, channel)?;
            match index % 3 {
                0 => line.intercept = kept(alpha, number(guest, value)?)?,
                1 => line.slope = kept(alpha, number(guest, value)?)?,
                _ => line.disabled = switch(guest, value)?,
            }
            Ok(Transfer::Linear(lines))
        }
        Transfer::Gamma(mut curves) => {
            let channel = index / 4;
            let alpha = channel == 3;
            let curve: &mut Curve = picked(&mut curves, channel)?;
            match index % 4 {
                0 => curve.amplitude = kept(alpha, number(guest, value)?)?,
                1 => curve.exponent = Some(number(guest, value)?).filter(|held| Real::ZERO.below(*held)).ok_or_else(unmeasured)?,
                2 => curve.offset = kept(alpha, number(guest, value)?)?,
                _ => return Err(unmeasured()),
            }
            Ok(Transfer::Gamma(curves))
        }
        Transfer::Discrete(mut steps) => {
            let held: &mut Steps = picked(&mut steps, index / 2)?;
            if !index.is_multiple_of(2) {
                return Err(unmeasured());
            }
            *held = table(guest, value)?;
            Ok(Transfer::Discrete(steps))
        }
    }
}

/// `channel` 番の色の関数。
fn picked<T>(held: &mut [T; 4], channel: u32) -> Result<&mut T, Halt> {
    (0u32..).zip(held).find(|(at, _)| *at == channel).map(|(_, held)| held).ok_or_else(unmeasured)
}
