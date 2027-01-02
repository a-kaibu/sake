//! ワールド変換の関数。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_gdiplus_rules::matrix::{Change, Matrix, Order};
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{EnumNumber, GpGraphics, GpMatrix};
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::objects::{answer, held, held_mut};

/// ワールド変換を `change` の行列にする。`change` が `None` なら InvalidParameter で変えない。
fn turn(state: &mut State<'_>, graphics: GpGraphics, change: impl FnOnce(&Matrix) -> Option<Matrix>) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.world = change(&held.world).ok_or(Status::InvalidParameter)?;
        Ok(())
    })
}

/// 逆にできる行列だけを通す。
fn regular(arithmetic: Arithmetic, matrix: Matrix) -> Option<Matrix> {
    arithmetic.changed(&matrix, Change::Invert).map(|_| matrix)
}

/// ワールド変換を `change` する。順が 0 でも 1 でもないか、結果が逆にできなければ InvalidParameter で変えない。
fn changed(state: &mut State<'_>, graphics: GpGraphics, order: EnumNumber, change: impl FnOnce(Order) -> Change) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    turn(state, graphics, |world| Order::of(order.0).and_then(|order| arithmetic.changed(world, change(order))).and_then(|made| regular(arithmetic, made)))
}

/// `GdipGetWorldTransform(描く先, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: どちらかが NULL なら InvalidParameter、他は行列をワールド変換にして Ok @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn get_world_transform(state: State<'_>, (graphics, matrix): (GpGraphics, GpMatrix)) -> Result<Answer, Halt> {
    let world = match held(state.graphics, graphics.0)? {
        Ok(held) => held.world,
        Err(status) => return Ok(answer(status)),
    };
    match held_mut(state.matrices, matrix.0)? {
        Ok(matrix) => {
            *matrix = world;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipSetWorldTransform(描く先, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: どちらかが NULL か、行列が逆にできなければ InvalidParameter で変えない。他は行列にして Ok @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn set_world_transform(mut state: State<'_>, (graphics, matrix): (GpGraphics, GpMatrix)) -> Result<Answer, Halt> {
    let by = match held(state.matrices, matrix.0)? {
        Ok(matrix) => *matrix,
        Err(status) => return Ok(answer(status)),
    };
    let arithmetic = state.arithmetic;
    turn(&mut state, graphics, |_| regular(arithmetic, by))
}

/// `GdipMultiplyWorldTransform(描く先, 行列, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL か順が 0 でも 1 でもないか、積が逆にできなければ InvalidParameter で変えない。行列が NULL なら何もせず Ok @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn multiply_world_transform(mut state: State<'_>, (graphics, matrix, order): (GpGraphics, GpMatrix, EnumNumber)) -> Result<Answer, Halt> {
    if matrix.0 == 0 {
        return state.adjust(graphics, |_| Ok(()));
    }
    let by = match held(state.matrices, matrix.0)? {
        Ok(matrix) => *matrix,
        Err(status) => return Ok(answer(status)),
    };
    changed(&mut state, graphics, order, |order| Change::Multiply(by, order))
}

/// `GdipResetWorldTransform(描く先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL なら InvalidParameter、他は恒等にして Ok @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn reset_world_transform(mut state: State<'_>, (graphics,): (GpGraphics,)) -> Result<Answer, Halt> {
    turn(&mut state, graphics, |_| Some(Matrix::IDENTITY))
}

/// `GdipRotateWorldTransform(描く先, 度, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 順が 0 でも 1 でもなければ InvalidParameter、他は回して Ok @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn rotate_world_transform(mut state: State<'_>, (graphics, degrees, order): (GpGraphics, Real, EnumNumber)) -> Result<Answer, Halt> {
    turn(&mut state, graphics, |world| Order::of(order.0).map(|order| world.rotated(degrees, order)))
}

/// `GdipScaleWorldTransform(描く先, x の倍率, y の倍率, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 順が 0 でも 1 でもないか、結果が逆にできなければ InvalidParameter で変えない。他は拡大して Ok @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn scale_world_transform(mut state: State<'_>, (graphics, x, y, order): (GpGraphics, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    changed(&mut state, graphics, order, |order| Change::Scale(x, y, order))
}

/// `GdipTranslateWorldTransform(描く先, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 順が 0 でも 1 でもなければ InvalidParameter、他は移して Ok。移動の量は確かめない @test(sake_gdiplus_core::graphics::calls::tests::the_world_transform_goes_through_matrices)
pub fn translate_world_transform(mut state: State<'_>, (graphics, x, y, order): (GpGraphics, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    turn(&mut state, graphics, |world| Order::of(order.0).and_then(|order| arithmetic.changed(world, Change::Translate(x, y, order))))
}
