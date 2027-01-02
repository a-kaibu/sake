//! 行列を書き換える関数。

use super::*;

/// ポインタ `handle` の行列を、順の番号 `order` で `change` した行列にする。
fn change(state: State<'_>, handle: GpMatrix, order: EnumNumber, change: impl FnOnce(&Matrix, Order) -> Option<Matrix>) -> Result<Answer, Halt> {
    match held_mut(state.matrices, handle.0)? {
        Ok(matrix) => {
            let Some(order) = Order::of(order.0) else { return Ok(answer(Status::InvalidParameter)) };
            let Some(changed) = change(matrix, order) else { return Ok(answer(Status::InvalidParameter)) };
            *matrix = changed;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipSetMatrixElements(行列, m11, m12, m21, m22, dx, dy)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL なら InvalidParameter、他は要素を全て替えて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn set_matrix_elements(state: State<'_>, (handle, m11, m12, m21, m22, dx, dy): (GpMatrix, Real, Real, Real, Real, Real, Real)) -> Result<Answer, Halt> {
    match held_mut(state.matrices, handle.0)? {
        Ok(matrix) => {
            *matrix = Matrix::of([m11, m12, m21, m22, dx, dy]);
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipMultiplyMatrix(行列, 掛ける行列, 順)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: どちらかが NULL なら InvalidParameter、同じ行列なら順によらず ObjectBusy、順が 0 でも 1 でもなければ InvalidParameter で、どれも行列を変えない。他は積にして Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn multiply_matrix(state: State<'_>, (matrix, by, order): (GpMatrix, GpMatrix, EnumNumber)) -> Result<Answer, Halt> {
    let factor = match held(state.matrices, by.0)? {
        Ok(factor) => *factor,
        Err(status) => return Ok(answer(status)),
    };
    if matrix == by {
        return Ok(answer(Status::ObjectBusy));
    }
    let arithmetic = state.arithmetic;
    change(state, matrix, order, |matrix, order| arithmetic.changed(matrix, Change::Multiply(factor, order)))
}

/// `GdipTranslateMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は移動を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn translate_matrix(state: State<'_>, (matrix, x, y, order): (GpMatrix, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    change(state, matrix, order, |matrix, order| arithmetic.changed(matrix, Change::Translate(x, y, order)))
}

/// `GdipScaleMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は拡大を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn scale_matrix(state: State<'_>, (matrix, x, y, order): (GpMatrix, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    change(state, matrix, order, |matrix, order| arithmetic.changed(matrix, Change::Scale(x, y, order)))
}

/// `GdipShearMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他はせん断を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn shear_matrix(state: State<'_>, (matrix, x, y, order): (GpMatrix, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    change(state, matrix, order, |matrix, order| arithmetic.changed(matrix, Change::Shear(x, y, order)))
}

/// `GdipRotateMatrix(行列, 度, 順)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は回転を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn rotate_matrix(state: State<'_>, (matrix, degrees, order): (GpMatrix, Real, EnumNumber)) -> Result<Answer, Halt> {
    change(state, matrix, order, |matrix, order| Some(matrix.rotated(degrees, order)))
}

/// `GdipInvertMatrix(行列)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL か逆が無ければ InvalidParameter で何も変えない。他は逆にして Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn invert_matrix(state: State<'_>, (handle,): (GpMatrix,)) -> Result<Answer, Halt> {
    match held_mut(state.matrices, handle.0)? {
        Ok(matrix) => {
            let Some(inverse) = state.arithmetic.changed(matrix, Change::Invert) else { return Ok(answer(Status::InvalidParameter)) };
            *matrix = inverse;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}
