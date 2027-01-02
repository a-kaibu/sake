//! 枠線を引く描く先とペン。

use sake_gdiplus_rules::cap::Arrow;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::ROUGH;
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
    /// 始めと終わりの矢じり (道や矢じりの端を持つペンだけ)。
    pub(super) heads: Option<[Option<Arrow>; 2]>,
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
    let heads = heading(&pen, (nib, &world, dots), graphics.smoothing, cornered || !pen.compound.marks().is_empty())?;
    // 矢じりの端は、形を別に重ねる。残りの端と継ぎ目は、他のペンと同じに調べる。
    let mut ends = pen.ends;
    if heads.is_some() {
        if pen.customs[0].is_some() {
            ends.start = 0;
        }
        if pen.customs[1].is_some() {
            ends.finish = 0;
        }
    }
    if !ends.drawable(cosmetic(nib, &world)) {
        return Err(Halt::Refused(GdiplusCase::PenEnds.into()));
    }
    let canvas = match canvas_of(state, &graphics)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let dashes = dashing(&pen, (nib, &world, dots), graphics.smoothing)?;
    if heads.is_some() && dashes.is_some() {
        return Err(Halt::Refused(GdiplusCase::PenEnds.into()));
    }
    let bands = banding(&pen, (nib, &world, dots), cornered || dashes.is_some())?;
    Ok(Ok(Stroking { smoothing: graphics.smoothing, color: pen.color(), nib, world, dots, canvas, dashes, bands, heads }))
}

/// 端の写しを持つペン `pen` の矢じり。持たなければ `None`。
///
/// # 契約
/// - 拒む: 1 でも 2 以上でもない太さ、塗る切れ込みの無い倍率 1 の矢じりでない端、不透明でない色、角のある図形や分け方を持つペン (`shaped`)、
///   画素でない単位、変換のある描く先、縁を滑らかにする描く先は `PenEnds`
/// - 後: 上の矢じり @test(sake::guests gdipcua::the_default_host_matches_windows)
fn heading(pen: &Pen, (nib, world, dots): (Nib, &Matrix, Real), smoothing: u32, shaped: bool) -> Result<Option<[Option<Arrow>; 2]>, Halt> {
    if pen.customs.iter().all(Option::is_none) {
        return Ok(None);
    }
    let refused = || Halt::Refused(GdiplusCase::PenEnds.into());
    // 1 画素の太さと 2 画素以上の太さで測っている。間の太さと 1 より細い太さは、本体の縁の画素が合わない。
    let measured = nib.thickness.equals(Real::ONE) || !nib.thickness.below(Real::of(2.0));
    if shaped || !measured || !pen.is_opaque() || !dots.equals(Real::ONE) || smoothing != ROUGH || !unmoved(world) {
        return Err(refused());
    }
    let mut heads = [None, None];
    for (head, custom) in heads.iter_mut().zip(&pen.customs) {
        if let Some(cap) = custom {
            *head = Some(cap.head().ok_or_else(refused)?);
        }
    }
    Ok(Some(heads))
}

/// 変換 `world` が何も動かさないか。
fn unmoved(world: &Matrix) -> bool {
    world.uniform().is_some_and(|(scale, shift)| scale.equals(Real::ONE) && shift.x.is_zero() && shift.y.is_zero())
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
    if shaped || !dots.equals(Real::ONE) || !unmoved(world) {
        return Err(Halt::Refused(GdiplusCase::CompoundLines.into()));
    }
    Ok(wide(nib).then(|| pen.compound.bands(nib.thickness)))
}
