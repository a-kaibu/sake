//! 枠線を引く描く先とペン。

use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::pen::Pen;
use sake_gdiplus_rules::pen::dash::Dash;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::{Nib, cosmetic, wide};
use sake_vector::real::Real;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::held;
use crate::paint::dashes::dashing;
use crate::paint::{Canvas, State, canvas_of};

/// 枠線を引く描く先とペン。
pub(super) struct Stroking {
    pub(super) smoothing: u32,
    pub(super) color: u32,
    pub(super) nib: Nib,
    pub(super) world: Matrix,
    pub(super) dots: Real,
    pub(super) canvas: Canvas,
    /// 点線と太さ (点線のペンだけ)。
    pub(super) dashes: Option<(Dash, Real)>,
    /// 分けて塗る帯 (分け方を持つ太いペンだけ)。
    pub(super) bands: Option<Vec<[Real; 2]>>,
}

/// 描く先とペンのハンドルを引き、描く絵を用意する。角のある枠線 (`cornered`) は一画素のペンだけを受け取る。
pub(super) fn stroking(state: &State<'_>, (graphics, pen): (u32, u32), cornered: bool) -> Result<Result<Stroking, Status>, Halt> {
    let graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Err(status)),
    };
    let pen = match held(state.pens, pen)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Err(status)),
    };
    let (world, dots) = (graphics.drawing(), graphics.page.dots());
    let nib = pen.nib(dots);
    if cornered && !cosmetic(nib, &world) {
        return Err(Halt::Refused(GdiplusCase::WidePath.into()));
    }
    if !pen.ends.drawable(cosmetic(nib, &world)) {
        return Err(Halt::Refused(GdiplusCase::PenEnds.into()));
    }
    let canvas = match canvas_of(state, &graphics)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let dashes = dashing(&pen, (nib, &world, dots), graphics.smoothing)?;
    let bands = banding(&pen, (nib, &world, dots), cornered || dashes.is_some())?;
    Ok(Ok(Stroking { smoothing: graphics.smoothing, color: pen.color(), nib, world, dots, canvas, dashes, bands }))
}

/// 分け方を持つペン `pen` の塗る帯。分けないか、1.5 画素以下で分けずに引く線は `None`。
///
/// # 契約
/// - 拒む: 変換があるか、単位が画素でないか、`plain` でない (角のある図形か破線) なら `CompoundLines`
/// - 後: 上の帯 @test(sake::guests gdippca::the_default_host_matches_windows)
fn banding(pen: &Pen, (nib, world, dots): (Nib, &Matrix, Real), shaped: bool) -> Result<Option<Vec<[Real; 2]>>, Halt> {
    if pen.compound.marks().is_empty() {
        return Ok(None);
    }
    if shaped || !dots.equals(Real::ONE) || !world.uniform().is_some_and(|(scale, shift)| scale.equals(Real::ONE) && shift.x.is_zero() && shift.y.is_zero()) {
        return Err(Halt::Refused(GdiplusCase::CompoundLines.into()));
    }
    Ok(wide(nib).then(|| pen.compound.bands(nib.thickness)))
}
