//! 行列を読む・掛ける・点を変換する関数。

use super::*;

/// `GdipSetMatrixElements(行列, m11, m12, m21, m22, dx, dy)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL なら InvalidParameter、他は要素を全て替えて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Real, Real, Real, Real, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_matrix_elements(ctx: &mut Ctx<'_, '_, Gdiplus>, (handle, m11, m12, m21, m22, dx, dy): (GpMatrix, Real, Real, Real, Real, Real, Real)) -> Result<Reply, End> {
    const API: &str = "GdipSetMatrixElements";
    match objects::held_mut::<Matrix>(ctx, API, handle.0)? {
        Ok(matrix) => {
            *matrix = Matrix::of([m11, m12, m21, m22, dx, dy]);
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetMatrixElements(行列, 六つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列か出力先が NULL なら InvalidParameter、他は m11, m12, m21, m22, dx, dy を書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va)) -> Result<Reply, End>)]
pub(super) fn get_matrix_elements(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (GpMatrix, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetMatrixElements";
    let matrix = match held_for_output::<Matrix>(ctx, API, matrix.0, out)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    let elements = matrix.elements().map(|element| element.bits().to_le_bytes());
    Ok(Reply::after(ctx.write_or_raise(out, elements.as_flattened())?, Status::Ok.reply()))
}

/// `GdipMultiplyMatrix(行列, 掛ける行列, 順)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: どちらかが NULL なら InvalidParameter、同じ行列なら順によらず ObjectBusy、順が 0 でも 1 でもなければ InvalidParameter で、どれも行列を変えない。他は積にして Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn multiply_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, by, order): (GpMatrix, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipMultiplyMatrix";
    let factor = match held_object::<Matrix>(ctx, API, by.0)? {
        Ok(factor) => factor,
        Err(status) => return Ok(status.reply()),
    };
    if matrix == by {
        return Ok(Status::ObjectBusy.reply());
    }
    change(ctx, API, matrix.0, order.0, |matrix, order| matrix.multiplied(&factor, order))
}

/// `GdipTranslateMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は移動を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn translate_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, x, y, order): (GpMatrix, Real, Real, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipTranslateMatrix";
    change(ctx, API, matrix.0, order.0, |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScaleMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は拡大を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn scale_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, x, y, order): (GpMatrix, Real, Real, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipScaleMatrix";
    change(ctx, API, matrix.0, order.0, |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipShearMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他はせん断を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn shear_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, x, y, order): (GpMatrix, Real, Real, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipShearMatrix";
    change(ctx, API, matrix.0, order.0, |matrix, order| matrix.sheared(x, y, order))
}

/// `GdipRotateMatrix(行列, 度, 順)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は回転を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn rotate_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, degrees, order): (GpMatrix, Real, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipRotateMatrix";
    change(ctx, API, matrix.0, order.0, |matrix, order| matrix.rotated(degrees, order))
}

/// `GdipInvertMatrix(行列)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL か逆が無ければ InvalidParameter で何も変えない。他は逆にして Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix,)) -> Result<Reply, End>)]
pub(super) fn invert_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (handle,): (GpMatrix,)) -> Result<Reply, End> {
    const API: &str = "GdipInvertMatrix";
    match objects::held_mut::<Matrix>(ctx, API, handle.0)? {
        Ok(matrix) => {
            let Some(inverse) = matrix.inverted() else { return Ok(Status::InvalidParameter.reply()) };
            *matrix = inverse;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipTransformMatrixPoints(行列, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_points`] の拒むもの
/// - 後: [`move_points`] の答えで、点を変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn transform_matrix_points(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (GpMatrix, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipTransformMatrixPoints";
    move_points(ctx, API, (matrix.0, points, count.0.cast_signed()), Matrix::point)
}

/// `GdipTransformMatrixPointsI(行列, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_whole_points`] の拒むもの
/// - 後: 数が負なら他の引数によらず OutOfMemory、他は [`move_whole_points`] の答えで、点を変換する。点が NULL でも確かめずに読む @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn transform_matrix_points_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (GpMatrix, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipTransformMatrixPointsI";
    let Ok(count) = usize::try_from(count.0.cast_signed()) else { return Ok(Status::OutOfMemory.reply()) };
    move_whole_points(ctx, API, (matrix.0, points, count), Matrix::point)
}

/// `GdipVectorTransformMatrixPoints(行列, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_points`] の拒むもの
/// - 後: [`move_points`] の答えで、ベクトルを変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vector_transform_matrix_points(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (GpMatrix, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipVectorTransformMatrixPoints";
    move_points(ctx, API, (matrix.0, points, count.0.cast_signed()), Matrix::vector)
}

/// `GdipVectorTransformMatrixPointsI(行列, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_whole_points`] の拒むもの
/// - 後: 行列か点が NULL か数が負なら InvalidParameter、他は [`move_whole_points`] の答えで、ベクトルを変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vector_transform_matrix_points_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (GpMatrix, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipVectorTransformMatrixPointsI";
    let count = match usize::try_from(count.0.cast_signed()) {
        Ok(count) if matrix.0 != 0 && points.get() != 0 => count,
        _ => return Ok(Status::InvalidParameter.reply()),
    };
    move_whole_points(ctx, API, (matrix.0, points, count), Matrix::vector)
}

/// `GdipIsMatrixInvertible(行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: [`objects::tell`] の答えで、逆があるか ([`Matrix::inverted`]) @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va)) -> Result<Reply, End>)]
pub(super) fn is_matrix_invertible(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (GpMatrix, Va)) -> Result<Reply, End> {
    const API: &str = "GdipIsMatrixInvertible";
    objects::tell(ctx, API, matrix.0, out, |matrix: &Matrix| Ok(u32::from(matrix.inverted().is_some())))
}

/// `GdipIsMatrixIdentity(行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: [`objects::tell`] の答えで、恒等とされるか ([`Matrix::is_identity`]) @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va)) -> Result<Reply, End>)]
pub(super) fn is_matrix_identity(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (GpMatrix, Va)) -> Result<Reply, End> {
    const API: &str = "GdipIsMatrixIdentity";
    objects::tell(ctx, API, matrix.0, out, |matrix: &Matrix| Ok(u32::from(matrix.is_identity())))
}

/// `GdipIsMatrixEqual(行列, 比べる行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: どちらかの行列が NULL なら InvalidParameter、他は [`objects::tell`] の答えで、同じポインタか [`Matrix::equals`] なら真 @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, GpMatrix, Va)) -> Result<Reply, End>)]
pub(super) fn is_matrix_equal(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, other, out): (GpMatrix, GpMatrix, Va)) -> Result<Reply, End> {
    const API: &str = "GdipIsMatrixEqual";
    let against = match held_object::<Matrix>(ctx, API, other.0)? {
        Ok(against) => against,
        Err(status) => return Ok(status.reply()),
    };
    objects::tell(ctx, API, matrix.0, out, |elements: &Matrix| Ok(u32::from(matrix == other || elements.equals(&against))))
}
