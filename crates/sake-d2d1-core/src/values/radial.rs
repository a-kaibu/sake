//! 円形グラデーションのブラシの値の方法。

use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Values, found, hand_over, structure};
use crate::drawing::given;

/// ID2D1RadialGradientBrush::SetCenter。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 中心を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn set_center(values: Values<'_>, (this, x, y): (ComObject, Real, Real)) -> Result<Answer, Halt> {
    *found(values.brushes.radial(this.0))?.center = [x, y];
    Ok(Answer::new(0))
}

/// ID2D1RadialGradientBrush::GetCenter。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 中心を書いて、書いた番地 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn get_center(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let point = *found(values.brushes.radial(this.0))?.center;
    structure(&mut values.guest, out, &point)
}

/// ID2D1RadialGradientBrush::SetGradientOriginOffset。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: ずれを持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn set_gradient_origin_offset(values: Values<'_>, (this, x, y): (ComObject, Real, Real)) -> Result<Answer, Halt> {
    *found(values.brushes.radial(this.0))?.offset = [x, y];
    Ok(Answer::new(0))
}

/// ID2D1RadialGradientBrush::GetGradientOriginOffset。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: ずれを書いて、書いた番地 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn get_gradient_origin_offset(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let point = *found(values.brushes.radial(this.0))?.offset;
    structure(&mut values.guest, out, &point)
}

/// ID2D1RadialGradientBrush::SetRadiusX。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 横の半径を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn set_radius_x(values: Values<'_>, (this, radius): (ComObject, Real)) -> Result<Answer, Halt> {
    let [side, _] = found(values.brushes.radial(this.0))?.radius;
    *side = radius;
    Ok(Answer::new(0))
}

/// ID2D1RadialGradientBrush::GetRadiusX。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 横の半径 (ST(0)) @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn get_radius_x(values: Values<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let [side, _] = *found(values.brushes.radial(this.0))?.radius;
    Ok(Answer::single(side.bits()))
}

/// ID2D1RadialGradientBrush::SetRadiusY。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 縦の半径を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn set_radius_y(values: Values<'_>, (this, radius): (ComObject, Real)) -> Result<Answer, Halt> {
    let [_, side] = found(values.brushes.radial(this.0))?.radius;
    *side = radius;
    Ok(Answer::new(0))
}

/// ID2D1RadialGradientBrush::GetRadiusY。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 縦の半径 (ST(0)) @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn get_radius_y(values: Values<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let [_, side] = *found(values.brushes.radial(this.0))?.radius;
    Ok(Answer::single(side.bits()))
}

/// ID2D1RadialGradientBrush::GetGradientStopCollection。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 色の並びの参照を一つ増やしてポインタを書く @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dradial::the_default_host_matches_windows)
pub fn get_radial_stop_collection(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let stops = found(values.brushes.radial(this.0))?.stops;
    hand_over(&mut values, stops, out)
}
