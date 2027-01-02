//! ID2D1Geometry::FillContainsPoint (guest/d2dcontains.golden)。

use sake_vector::figure::contains::contains;
use sake_vector::matrix::{IDENTITY, Matrix};
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Figures, answered};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};

/// ID2D1Geometry::FillContainsPoint。点は値で受ける。
///
/// # 契約
/// - 拒む: 図形でないか、NULL の出力か、曲線の分け方で答えが変わりうる点
/// - 後: 塗る所にあれば 1、無ければ 0 を書いて 0、閉じていない道は D2DERR_WRONG_STATE @test(sake_d2d1_core::figures::tests::points_are_judged) @test(sake::guests d2dcontains::the_default_host_matches_windows)
pub fn fill_contains_point(mut figures: Figures<'_>, (this, x, y, world, tolerance, out): (ComObject, Real, Real, Va, Real, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let Some(shape) = figures.objects.shape(this.0).map_err(refused)? else { return Ok(Answer::new(WRONG_STATE)) };
    let matrix: Matrix = if world.get() == 0 { IDENTITY } else { words::<6>(&mut figures.guest, world)?.map(Real::from_bits) };
    let Some(inside) = contains(&shape, matrix, [x, y], tolerance) else { return Err(refused(D2d1Case::UnmeasuredPoint)) };
    answered(figures, out, &[u32::from(inside)])
}
