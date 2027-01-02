//! `GdipTransformPoints(I)`。

use sake_gdiplus_rules::graphics::Space;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_gdiplus_rules::matrix::{Carried, Mover};
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{DataLength, EnumNumber, GpGraphics};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::cases::GdiplusCase;
use crate::objects::{answer, held};
use crate::points::{read_wholes, reals, write_wholes};

type Args = (GpGraphics, EnumNumber, EnumNumber, Va, DataLength);

/// 確かめた引数から決まる移し方。
struct Moving {
    matrix: Matrix,
    mover: Mover,
    arithmetic: Arithmetic,
    count: i32,
}

/// 引数を確かめて、移し方にする。答えが決まれば `Err`。
fn asked(state: &State<'_>, (graphics, to, from, points, count): Args) -> Result<Result<Moving, Answer>, Halt> {
    let count = count.0.cast_signed();
    let held = match held(state.graphics, graphics.0)? {
        Ok(held) => held,
        Err(status) => return Ok(Err(answer(status))),
    };
    let (Some(to), Some(from)) = (Space::of(to.0), Space::of(from.0)) else { return Ok(Err(answer(Status::InvalidParameter))) };
    if points.get() == 0 || count <= 0 {
        return Ok(Err(answer(Status::InvalidParameter)));
    }
    if !held.converts(held.page.unit.number()) {
        return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
    }
    let Some(matrix) = held.space_transform(from, to, state.arithmetic) else { return Err(Halt::Refused(GdiplusCase::SingularSpace.into())) };
    let arithmetic = state.arithmetic;
    Ok(Ok(Moving { matrix, mover: arithmetic.mover(Carried::Points), arithmetic, count }))
}

/// `GdipTransformPoints(描く先, 移し先の空間, 元の空間, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、96 dpi でない絵の長さの単位は `ImageDpi`、逆の無い変換は `SingularSpace`
/// - 後: 描く先か点が NULL、空間が 0 から 2 の外、数が 0 以下なら InvalidParameter、他は点を順に移して Ok @test(sake::guests gdiptp::the_default_host_matches_windows)
pub fn transform_points(mut state: State<'_>, args: Args) -> Result<Answer, Halt> {
    let Moving { matrix, mover, arithmetic, count } = match asked(&state, args)? {
        Ok(found) => found,
        Err(told) => return Ok(told),
    };
    if !arithmetic.is_identity(&matrix) {
        reals(&mut state.guest, args.3, count, |point| mover(&matrix, point))?;
    }
    Ok(answer(Status::Ok))
}

/// `GdipTransformPointsI(描く先, 移し先の空間, 元の空間, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`transform_points`] の拒むもの、点が多すぎれば `ManyPoints`
/// - 後: [`transform_points`] と同じで、点を REAL に直して移し、丸めて書く @test(sake::guests gdiptp::the_default_host_matches_windows)
pub fn transform_points_i(mut state: State<'_>, args: Args) -> Result<Answer, Halt> {
    let Moving { matrix, mover, arithmetic, count } = match asked(&state, args)? {
        Ok(found) => found,
        Err(told) => return Ok(told),
    };
    let copy = read_wholes(&mut state.guest, args.3, usize::try_from(count).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))?, |value| arithmetic.whole(value))?;
    write_wholes(&mut state.guest, args.3, &copy, |point| mover(&matrix, point), |value| arithmetic.to_int(value))?;
    Ok(answer(Status::Ok))
}
