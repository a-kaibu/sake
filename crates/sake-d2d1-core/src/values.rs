//! ブラシ、円形グラデーション、レイヤーの値を読み書きする方法。全て Windows 実機 (guest/d2dbrush.golden・d2dradial.golden・
//! d2dlayer.golden) で測った。値は渡したまま持つ (負、NaN、無限大も)。

use sake_vector::brush::Look;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};

#[cfg(test)]
mod tests;

/// 線形グラデーションのブラシの値。
pub struct Linear<'a> {
    /// 始めの点。
    pub start: &'a mut [Real; 2],
    /// 終わりの点。
    pub end: &'a mut [Real; 2],
    /// 色の並びのポインタ。
    pub stops: u32,
}

/// 円形グラデーションのブラシの値。
pub struct Radial<'a> {
    /// 中心。
    pub center: &'a mut [Real; 2],
    /// 中心から原点へのずれ。
    pub offset: &'a mut [Real; 2],
    /// 横と縦の半径。
    pub radius: &'a mut [Real; 2],
    /// 色の並びのポインタ。
    pub stops: u32,
}

/// ブラシとレイヤーの物を番地で引く。どの方法も、その種類でなければ `None`。
pub trait Brushes {
    /// 番地 `at` のブラシ (どの種類でも) の濃さと変換。
    fn look(&mut self, at: u32) -> Option<&mut Look>;
    /// 番地 `at` の単色のブラシの色。
    fn color(&mut self, at: u32) -> Option<&mut [Real; 4]>;
    /// 番地 `at` の線形グラデーションのブラシ。
    fn linear(&mut self, at: u32) -> Option<Linear<'_>>;
    /// 番地 `at` の円形グラデーションのブラシ。
    fn radial(&mut self, at: u32) -> Option<Radial<'_>>;
    /// 番地 `at` のレイヤーの大きさ。
    fn layer(&self, at: u32) -> Option<[Real; 2]>;
    /// 番地 `at` の物の参照を一つ増やす。
    ///
    /// # Errors
    ///
    /// 物でなければ `NotObject`、数があふれれば資源の上限。
    fn add_ref(&mut self, at: u32) -> Result<(), Halt>;
}

/// 値の方法の借りる状態。
pub struct Values<'a> {
    /// ブラシとレイヤー。
    pub brushes: &'a mut dyn Brushes,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// その種類の物でなければ止まる。
fn found<T>(held: Option<T>) -> Result<T, Halt> {
    held.ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 語の並びを実数の並びにする。
fn reals<const COUNT: usize>(words: [u32; COUNT]) -> [Real; COUNT] {
    words.map(Real::from_bits)
}

/// 実数の並び `values` を番地 `out` に書き、`out` を答える (構造体を返す方法)。
fn structure(guest: &mut Guest<'_>, out: Va, values: &[Real]) -> Result<Answer, Halt> {
    let values: Vec<u32> = values.iter().map(|value| value.bits()).collect();
    put(guest, out, &values)?;
    Ok(Answer::new(out.get()))
}

/// 色の並び `stops` の参照を一つ増やして、番地 `out` に書く。
fn hand_over(values: &mut Values<'_>, stops: u32, out: Va) -> Result<Answer, Halt> {
    values.brushes.add_ref(stops)?;
    values.guest.write(out, &stops.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// ID2D1Brush::SetOpacity。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 濃さを持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn set_opacity(values: Values<'_>, (this, opacity): (ComObject, Real)) -> Result<Answer, Halt> {
    found(values.brushes.look(this.0))?.opacity = opacity;
    Ok(Answer::new(0))
}

/// ID2D1Brush::GetOpacity。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 濃さ (ST(0)) @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_opacity(values: Values<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::single(found(values.brushes.look(this.0))?.opacity.bits()))
}

/// ID2D1Brush::SetTransform。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 行列を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn set_transform(mut values: Values<'_>, (this, matrix): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[matrix])?;
    let matrix = reals(words::<6>(&mut values.guest, matrix)?);
    found(values.brushes.look(this.0))?.matrix = matrix;
    Ok(Answer::new(0))
}

/// ID2D1Brush::GetTransform。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 6 個の数を書いて 0 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_transform(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let matrix = found(values.brushes.look(this.0))?.matrix.map(Real::bits);
    put(&mut values.guest, out, &matrix)?;
    Ok(Answer::new(0))
}

/// ID2D1SolidColorBrush::SetColor。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 色を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn set_color(mut values: Values<'_>, (this, color): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[color])?;
    let color = reals(words::<4>(&mut values.guest, color)?);
    *found(values.brushes.color(this.0))? = color;
    Ok(Answer::new(0))
}

/// ID2D1SolidColorBrush::GetColor。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 赤、緑、青、透けを書いて、書いた番地 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_color(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let color = *found(values.brushes.color(this.0))?;
    structure(&mut values.guest, out, &color)
}

/// ID2D1LinearGradientBrush::SetStartPoint。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 始めの点を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn set_start_point(values: Values<'_>, (this, x, y): (ComObject, Real, Real)) -> Result<Answer, Halt> {
    *found(values.brushes.linear(this.0))?.start = [x, y];
    Ok(Answer::new(0))
}

/// ID2D1LinearGradientBrush::GetStartPoint。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 始めの点を書いて、書いた番地 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_start_point(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let point = *found(values.brushes.linear(this.0))?.start;
    structure(&mut values.guest, out, &point)
}

/// ID2D1LinearGradientBrush::SetEndPoint。
///
/// # 契約
/// - 拒む: その物でない (`NotObject`)
/// - 後: 終わりの点を持つ @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn set_end_point(values: Values<'_>, (this, x, y): (ComObject, Real, Real)) -> Result<Answer, Halt> {
    *found(values.brushes.linear(this.0))?.end = [x, y];
    Ok(Answer::new(0))
}

/// ID2D1LinearGradientBrush::GetEndPoint。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 終わりの点を書いて、書いた番地 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_end_point(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let point = *found(values.brushes.linear(this.0))?.end;
    structure(&mut values.guest, out, &point)
}

/// ID2D1LinearGradientBrush::GetGradientStopCollection。
///
/// # 契約
/// - 拒む: その物でないか、NULL の番地
/// - 後: 色の並びの参照を一つ増やしてポインタを書く @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_linear_stop_collection(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let stops = found(values.brushes.linear(this.0))?.stops;
    hand_over(&mut values, stops, out)
}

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

/// ID2D1Layer::GetSize。
///
/// # 契約
/// - 拒む: レイヤーでないか、NULL の番地
/// - 後: 大きさを書いて、書いた番地 @test(sake_d2d1_core::values::tests::values_round_trip) @test(sake::guests d2dlayer::the_default_host_matches_windows)
pub fn get_layer_size(mut values: Values<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let size = found(values.brushes.layer(this.0))?;
    structure(&mut values.guest, out, &size)
}
