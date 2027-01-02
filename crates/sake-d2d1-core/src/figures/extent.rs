//! ID2D1Geometry::GetBounds (guest/d2dgeombox.golden)。

use sake_vector::figure::extent::extent;
use sake_vector::matrix::{IDENTITY, Matrix};
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Figures, answered};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};

use sake_vector::scene::WRONG_STATE;

/// ID2D1Geometry::GetBounds。
///
/// # 契約
/// - 拒む: 図形でないか、NULL の出力か、計算の順が分からない曲線と有限でない点
/// - 変える: 閉じた図形なら出力の 4 語
/// - 後: 行列 (NULL なら何もしない行列) で移した塗る図を囲む長方形を書いて 0、閉じていない道は D2DERR_WRONG_STATE @test(sake_d2d1_core::figures::tests::bounds_are_written) @test(sake::guests d2dgeombox::the_default_host_matches_windows)
pub fn get_bounds(mut figures: Figures<'_>, (this, world, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let Some(shape) = figures.objects.shape(this.0).map_err(refused)? else { return Ok(Answer::new(WRONG_STATE)) };
    let matrix: Matrix = if world.get() == 0 { IDENTITY } else { words::<6>(&mut figures.guest, world)?.map(Real::from_bits) };
    let Some(edges) = extent(&shape, matrix) else { return Err(refused(D2d1Case::UnmeasuredBounds)) };
    answered(figures, out, &edges.map(Real::bits))
}
