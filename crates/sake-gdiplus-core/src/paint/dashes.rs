//! 点線の分け方。

use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::ROUGH;
use sake_gdiplus_rules::pen::Pen;
use sake_gdiplus_rules::pen::dash::Dash;
use sake_gdiplus_rules::stroke::{Nib, cosmetic};
use sake_vector::real::Real;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;

/// 線分の並び `segments` を、太さ `width` の点線 `dash` の引くところの線分にする。一つの図形の線分は一つ。
pub(super) fn dashed(segments: &[[Real; 4]], dash: &Dash, width: Real) -> Result<Vec<[Real; 4]>, Halt> {
    let refused = || Halt::Refused(GdiplusCase::DashedPen.into());
    let [[x1, y1, x2, y2]] = *segments else { return Err(refused()) };
    let (across, down) = (x2 - x1, y2 - y1);
    let length = (across * across + down * down).root();
    let spans = dash.spans(width, length).ok_or_else(refused)?;
    Ok(spans.into_iter().map(|[start, end]| [x1 + across * start / length, y1 + down * start / length, x1 + across * end / length, y1 + down * end / length]).collect())
}

/// ペン `pen` の点線と太さ。実線なら `None`。太い線を、拡大も変換もせず、平らな端と滑らかにしない縁で引くときだけ
/// 測った (guest/gdipdsd.golden)。
pub(super) fn dashing(pen: &Pen, (nib, world, dots): (Nib, &Matrix, Real), smoothing: u32) -> Result<Option<(Dash, Real)>, Halt> {
    if !pen.dash.dashed() {
        return Ok(None);
    }
    let plain = world.uniform().is_some_and(|(scale, shift)| scale.equals(Real::ONE) && shift.x.is_zero() && shift.y.is_zero()) && dots.equals(Real::ONE);
    if cosmetic(nib, world) || !plain || smoothing != ROUGH || pen.ends.dash != 0 {
        return Err(Halt::Refused(GdiplusCase::DashedPen.into()));
    }
    Ok(Some((pen.dash.clone(), pen.width())))
}
