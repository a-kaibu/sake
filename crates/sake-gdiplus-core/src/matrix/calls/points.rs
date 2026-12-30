//! 点の並びを行列で移す関数。

use super::*;

/// REAL の点の並びの変換 `transform` を、`points` の `count` 個の点へその場で当てる。触れられない点で止まり、その前の点は変わっている。
fn move_points(mut state: State<'_>, (handle, points, count): (GpMatrix, Va, DataLength), transform: fn(&Matrix, Point) -> Point) -> Result<Answer, Halt> {
    let matrix = match held(state.matrices, handle.0)? {
        Ok(matrix) => *matrix,
        Err(status) => return Ok(answer(status)),
    };
    let count = count.0.cast_signed();
    if points.get() == 0 || count <= 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if matrix.is_identity() {
        return Ok(answer(Status::Ok));
    }
    let mut at = points;
    for _ in 0..count {
        let x = words::<1>(&mut state.guest, at)?;
        let y = words::<1>(&mut state.guest, at.wrapping_add(4))?;
        let Point { x, y } = transform(&matrix, Point { x: Real::from_bits(x[0]), y: Real::from_bits(y[0]) });
        state.guest.write(at, &x.bits().to_le_bytes())?;
        state.guest.write(at.wrapping_add(4), &y.bits().to_le_bytes())?;
        at = at.wrapping_add(8);
    }
    Ok(answer(Status::Ok))
}

/// INT の点の並びの変換 `transform` を、`points` の `count` 個の点へ当てる。GDI+ は全ての点を REAL の写しに読んでから変換し、丸めて書き戻す。
fn move_whole_points(mut state: State<'_>, (handle, points, count): (GpMatrix, Va, usize), transform: fn(&Matrix, Point) -> Point) -> Result<Answer, Halt> {
    if count > MOST_POINTS {
        return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
    }
    let mut copy = Vec::new();
    let mut at = points;
    for _ in 0..count {
        let [x, y] = words::<2>(&mut state.guest, at)?;
        copy.push(Point { x: whole(x), y: whole(y) });
        at = at.wrapping_add(8);
    }
    let matrix = match held(state.matrices, handle.0)? {
        Ok(matrix) => *matrix,
        Err(status) => return Ok(answer(status)),
    };
    if count == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let mut at = points;
    for point in &copy {
        let Point { x, y } = transform(&matrix, *point);
        state.guest.write(at, &x.to_int().to_le_bytes())?;
        state.guest.write(at.wrapping_add(4), &y.to_int().to_le_bytes())?;
        at = at.wrapping_add(8);
    }
    Ok(answer(Status::Ok))
}

/// `GdipTransformMatrixPoints(行列, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列か並びが NULL か数が 0 以下なら InvalidParameter、恒等の行列なら点に触れずに Ok、他は点を初めから順に変えて Ok。触れられない点で access violation (その前の点は変わっている) @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn transform_matrix_points(state: State<'_>, args: (GpMatrix, Va, DataLength)) -> Result<Answer, Halt> {
    move_points(state, args, Matrix::point)
}

/// `GdipVectorTransformMatrixPoints(行列, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: [`transform_matrix_points`] と同じで、ベクトルを変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn vector_transform_matrix_points(state: State<'_>, args: (GpMatrix, Va, DataLength)) -> Result<Answer, Halt> {
    move_points(state, args, Matrix::vector)
}

/// `GdipTransformMatrixPointsI(行列, INT の点, 数)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、数が多すぎれば `ManyPoints`
/// - 後: 数が負なら他の引数によらず OutOfMemory。点を全て読み、読めなければ access violation で何も書かない。行列が NULL か数が 0 なら InvalidParameter、他は変換した点を丸めて書いて Ok。点が NULL でも確かめずに読む @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn transform_matrix_points_i(state: State<'_>, (matrix, points, count): (GpMatrix, Va, DataLength)) -> Result<Answer, Halt> {
    let Ok(count) = usize::try_from(count.0.cast_signed()) else { return Ok(answer(Status::OutOfMemory)) };
    move_whole_points(state, (matrix, points, count), Matrix::point)
}

/// `GdipVectorTransformMatrixPointsI(行列, INT の点, 数)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、数が多すぎれば `ManyPoints`
/// - 後: 行列か点が NULL か数が負なら InvalidParameter、他は [`transform_matrix_points_i`] と同じで、ベクトルを変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn vector_transform_matrix_points_i(state: State<'_>, (matrix, points, count): (GpMatrix, Va, DataLength)) -> Result<Answer, Halt> {
    let count = match usize::try_from(count.0.cast_signed()) {
        Ok(count) if matrix.0 != 0 && points.get() != 0 => count,
        _ => return Ok(answer(Status::InvalidParameter)),
    };
    move_whole_points(state, (matrix, points, count), Matrix::vector)
}
