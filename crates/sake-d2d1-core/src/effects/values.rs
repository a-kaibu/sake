//! SetValue で渡した値を持つエフェクトを作る。

use sake_vector::blit::Composite;
use sake_vector::effect::Recolor;
use sake_vector::effect::blends::Blend;
use sake_vector::effect::shapes::{Given, Scaling, Warp, cropping};
use sake_vector::effect::spread::Spread;
use sake_vector::picture::Extend;
use sake_vector::effect::tones::Tone;
use sake_vector::real::Real;
use sake_winapi::args::Capacity;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Effect, neighbors, noises, transfers};
use crate::cases::D2d1Case;
use crate::drawing::{refused, words};

/// 測っていない値。
pub(super) fn unmeasured() -> Halt {
    refused(D2d1Case::UnmeasuredEffect)
}

/// 番地 `data` の `size` バイトを `N` 個の DWORD として読む。大きさが違えば拒む。
pub(super) fn sized<const N: usize>(guest: &mut Guest<'_>, (data, size): (Va, Capacity)) -> Result<[u32; N], Halt> {
    if usize::try_from(size.0).ok() != N.checked_mul(4) {
        return Err(unmeasured());
    }
    words::<N>(guest, data)
}

/// 並べる長方形と切り出す長方形。整数の、中身のある長方形だけを測った。
fn tile(area: [Real; 4]) -> Option<[i32; 4]> {
    let whole = |value: Real| {
        let down = value.floored();
        (Real::from_int(down).equals(value) && value.abs().below(Real::of(65536.0))).then_some(down)
    };
    let [left, top, right, bottom] = area;
    let [left, top, right, bottom] = [whole(left)?, whole(top)?, whole(right)?, whole(bottom)?];
    (left < right && top < bottom).then_some([left, top, right, bottom])
}

/// 番地 `data` の 0 か 1 の値。
pub(super) fn switch(guest: &mut Guest<'_>, value: (Va, Capacity)) -> Result<bool, Halt> {
    match sized::<1>(guest, value)? {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err(unmeasured()),
    }
}

/// 番地 `data` の、0 から `most` までの数。
fn within(guest: &mut Guest<'_>, value: (Va, Capacity), most: Real) -> Result<Real, Halt> {
    let [bits] = sized::<1>(guest, value)?;
    let number = Real::from_bits(bits);
    (Real::ZERO.at_most(number) && number.at_most(most)).then_some(number).ok_or_else(unmeasured)
}

/// エフェクト `held` の `index` 番の値を番地の値にしたもの。
///
/// # 契約
/// - 拒む: そのエフェクトに無い番号か、大きさの違う値か、有限でない行列や係数か、知らない重ね方か、0 から 1 の外の彩度と透明度か、0 から 360 の外の角か、測っていない長方形・変換・引き方・縁
/// - 後: 渡した値を持ち、他の値と入力はそのまま @test(sake_d2d1_core::effects::tests::values_are_checked_and_kept) @test(sake::guests d2daffine::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、読めないメモリ。
pub(super) fn changed(guest: &mut Guest<'_>, held: Effect, index: u32, value: (Va, Capacity)) -> Result<Effect, Halt> {
    match (held, index) {
        (Effect::Flood(_), 0) => Ok(Effect::Flood(sized::<4>(guest, value)?.map(Real::from_bits))),
        (Effect::Noise(noise), index) => Ok(Effect::Noise(noises::changed(guest, noise, index, value)?)),
        (Effect::ColorMatrix { input, .. }, 0) => recoloring(guest, value, input),
        (Effect::Composite { inputs, .. }, 0) => {
            let [number] = sized::<1>(guest, value)?;
            let mode = usize::try_from(number).ok().and_then(|number| Composite::ALL.get(number).copied()).ok_or_else(unmeasured)?;
            Ok(Effect::Composite { mode, inputs })
        }
        (Effect::Crop { hard, input, .. }, 0) => {
            let area = cropping(sized::<4>(guest, value)?.map(Real::from_bits)).ok_or_else(unmeasured)?;
            Ok(Effect::Crop { area, hard, input })
        }
        (Effect::Crop { area, input, .. }, 1) => Ok(Effect::Crop { area, hard: switch(guest, value)?, input }),
        // 線形 (1) が既定で、0 が最も近い画素。
        (Effect::Affine { warp, hard, input, .. }, 0) => Ok(Effect::Affine { warp, nearest: !switch(guest, value)?, hard, input }),
        (Effect::Affine { warp, nearest, input, .. }, 1) => Ok(Effect::Affine { warp, nearest, hard: switch(guest, value)?, input }),
        (Effect::Affine { nearest, hard, input, .. }, 2) => {
            let warp = Warp::of(Given { matrix: sized::<6>(guest, value)?.map(Real::from_bits) }).ok_or_else(unmeasured)?;
            Ok(Effect::Affine { warp, nearest, hard, input })
        }
        (Effect::Scale { scaling, nearest, hard, input }, 0) => {
            let scale = sized::<2>(guest, value)?.map(Real::from_bits);
            Ok(Effect::Scale { scaling: Scaling { scale, ..scaling }, nearest, hard, input })
        }
        (Effect::Scale { scaling, nearest, hard, input }, 1) => {
            let center = sized::<2>(guest, value)?.map(Real::from_bits);
            Ok(Effect::Scale { scaling: Scaling { center, ..scaling }, nearest, hard, input })
        }
        (Effect::Scale { scaling, hard, input, .. }, 2) => Ok(Effect::Scale { scaling, nearest: !switch(guest, value)?, hard, input }),
        (Effect::Scale { scaling, nearest, input, .. }, 3) => Ok(Effect::Scale { scaling, nearest, hard: switch(guest, value)?, input }),
        (Effect::Atlas { input, .. }, 0) => {
            let area = tile(sized::<4>(guest, value)?.map(Real::from_bits)).filter(|&[left, top, ..]| left >= 0 && top >= 0).ok_or_else(unmeasured)?;
            Ok(Effect::Atlas { area, input })
        }
        (Effect::Arithmetic { inputs, .. }, 0) => {
            let coefficients = sized::<4>(guest, value)?.map(Real::from_bits);
            coefficients.iter().all(|held| held.is_finite()).then_some(Effect::Arithmetic { coefficients, inputs }).ok_or_else(unmeasured)
        }
        // 出力を 0 から 1 に収める指定は、8 ビットの出力を変えない。
        (Effect::Arithmetic { .. }, 1) => switch(guest, value).map(|_| held),
        (Effect::Tone { tone: Tone::Saturation(_), input }, 0) => Ok(Effect::Tone { tone: Tone::Saturation(within(guest, value, Real::ONE)?), input }),
        (Effect::Tone { tone: Tone::Opacity(_), input }, 0) => Ok(Effect::Tone { tone: Tone::Opacity(within(guest, value, Real::ONE)?), input }),
        (Effect::Tone { tone: Tone::Hue(_), input }, 0) => Ok(Effect::Tone { tone: Tone::Hue(within(guest, value, Real::of(360.0))?), input }),
        (Effect::Transfer { transfer, input }, index) => Ok(Effect::Transfer { transfer: transfers::changed(guest, transfer, index, value)?, input }),
        (Effect::Spread { spread: Spread::Tile(_), input }, 0) => {
            let area = tile(sized::<4>(guest, value)?.map(Real::from_bits)).ok_or_else(unmeasured)?;
            Ok(Effect::Spread { spread: Spread::Tile(area), input })
        }
        (Effect::Spread { spread: Spread::Border(edges), input }, 0 | 1) => {
            let edge = match sized::<1>(guest, value)? {
                [0] => Extend::Clamp,
                [1] => Extend::Wrap,
                [2] => Extend::Mirror,
                _ => return Err(unmeasured()),
            };
            let [across, down] = edges;
            let edges = if index == 0 { [edge, down] } else { [across, edge] };
            Ok(Effect::Spread { spread: Spread::Border(edges), input })
        }
        (Effect::Neighbor { neighborhood, input }, index) => Ok(Effect::Neighbor { neighborhood: neighbors::changed(guest, neighborhood, index, value)?, input }),
        (Effect::Blend { inputs, .. }, 0) => {
            let [number] = sized::<1>(guest, value)?;
            let mode = Blend::of(number).ok_or_else(unmeasured)?;
            Ok(Effect::Blend { mode, inputs })
        }
        (Effect::Flood(_) | Effect::ColorMatrix { .. } | Effect::Composite { .. } | Effect::Crop { .. } | Effect::Affine { .. } | Effect::Scale { .. } | Effect::Atlas { .. } | Effect::Arithmetic { .. } | Effect::Tone { .. } | Effect::Spread { .. } | Effect::Blend { .. }, _) => Err(unmeasured()),
    }
}

/// 番地 `data` の行列を持つ、入力が `input` の ColorMatrix。
fn recoloring(guest: &mut Guest<'_>, value: (Va, Capacity), input: u32) -> Result<Effect, Halt> {
    let values = sized::<20>(guest, value)?;
    let mut matrix = Recolor::IDENTITY;
    for (held, value) in matrix.0.iter_mut().flatten().zip(values) {
        *held = Real::from_bits(value);
    }
    if !matrix.is_finite() {
        return Err(unmeasured());
    }
    Ok(Effect::ColorMatrix { matrix, input })
}
