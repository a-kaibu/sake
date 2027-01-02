//! ID2D1Geometry::ComputeArea と ComputeLength (guest/d2dmeasure.golden)。

use sake_vector::figure::Figure;
use sake_vector::figure::measure::{area, length};
use sake_vector::matrix::Matrix;
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Figures, answered, placed};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused};

/// ID2D1Geometry::ComputeArea。直線の形は許容値によらない。
///
/// # 契約
/// - 拒む: 図形でないか、NULL の出力か、計算の順が分からない形
/// - 後: 行列で移した塗る所の面積を書いて 0、閉じていない道は D2DERR_WRONG_STATE @test(sake_d2d1_core::figures::tests::sizes_are_measured) @test(sake::guests d2dmeasure::the_default_host_matches_windows)
pub fn compute_area(figures: Figures<'_>, (this, world, _tolerance, out): (ComObject, Va, Real, Va)) -> Result<Answer, Halt> {
    measured(figures, (this, world, out), area)
}

/// ID2D1Geometry::ComputeLength。直線の形は許容値によらない。
///
/// # 契約
/// - 拒む: 図形でないか、NULL の出力か、曲線か変換のある図形
/// - 後: 行列で移した線の長さの和を書いて 0、閉じていない道は D2DERR_WRONG_STATE @test(sake_d2d1_core::figures::tests::sizes_are_measured) @test(sake::guests d2dmeasure::the_default_host_matches_windows)
pub fn compute_length(figures: Figures<'_>, (this, world, _tolerance, out): (ComObject, Va, Real, Va)) -> Result<Answer, Halt> {
    measured(figures, (this, world, out), length)
}

/// 図形の大きさを `size` で測って、番地 `out` に書く。
fn measured(mut figures: Figures<'_>, (this, world, out): (ComObject, Va, Va), size: fn(&Figure, Matrix) -> Option<Real>) -> Result<Answer, Halt> {
    given(&[out])?;
    let Some((shape, matrix)) = placed(&mut figures, this, world)? else { return Ok(Answer::new(WRONG_STATE)) };
    let Some(found) = size(&shape, matrix) else { return Err(refused(D2d1Case::UnmeasuredMeasure)) };
    answered(figures, out, &[found.bits()])
}
