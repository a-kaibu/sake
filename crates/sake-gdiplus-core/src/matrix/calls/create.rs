//! 行列を作る・複製する・消す関数。

use super::*;
use sake_winapi::portable::HandleOut;

/// `GdipCreateMatrix(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は恒等の行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn create_matrix(mut state: State<'_>, (out,): (HandleOut,)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Matrix::IDENTITY, out),
    }
}

/// `GdipCreateMatrix2(m11, m12, m21, m22, dx, dy, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は要素のビットのままの行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn create_matrix2(mut state: State<'_>, (m11, m12, m21, m22, dx, dy, out): (Real, Real, Real, Real, Real, Real, HandleOut)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Matrix::of([m11, m12, m21, m22, dx, dy]), out),
    }
}

/// 長方形 `rect` の左上・右上・左下を三点 `places` へ移す行列を作り、ポインタを `out` へ書く。数は `real` で読む。
fn give_onto(mut state: State<'_>, (rect, places, out): (Va, Va, HandleOut), real: fn(Arithmetic, u32) -> Real) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at(), rect, places]) {
        return Ok(answer(status));
    }
    let arithmetic = state.arithmetic;
    let rect = words::<4>(&mut state.guest, rect)?.map(|value| real(arithmetic, value));
    let [a, b, c, d, e, f] = words::<6>(&mut state.guest, places)?.map(|value| real(arithmetic, value));
    if let Some(matrix) = arithmetic.onto(rect, [Point { x: a, y: b }, Point { x: c, y: d }, Point { x: e, y: f }]) {
        state.give(matrix, out)
    } else {
        state.guest.write(out.at(), &out.encoded(0))?;
        Ok(answer(Status::OutOfMemory))
    }
}

/// `GdipCreateMatrix3(長方形, 三点, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter で出力先に触れない。潰れた長方形なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。読み書きできなければ access violation @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn create_matrix3(state: State<'_>, args: (Va, Va, HandleOut)) -> Result<Answer, Halt> {
    give_onto(state, args, |_, value| Real::from_bits(value))
}

/// `GdipCreateMatrix3I(整数の長方形, 整数の三点, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: [`create_matrix3`] の答え。整数は最も近い REAL に直してから計算する @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn create_matrix3i(state: State<'_>, args: (Va, Va, HandleOut)) -> Result<Answer, Halt> {
    give_onto(state, args, |arithmetic, value| arithmetic.whole(value.cast_signed()))
}

/// `GdipCloneMatrix(行列, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: 行列か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ要素の新しい行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn clone_matrix(mut state: State<'_>, (matrix, out): (GpMatrix, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let matrix = match held(state.matrices, matrix.0)? {
        Ok(matrix) => *matrix,
        Err(status) => return Ok(answer(status)),
    };
    state.give(matrix, out)
}

/// `GdipDeleteMatrix(行列)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 行列が NULL なら InvalidParameter、他は行列を消して Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
pub fn delete_matrix(state: State<'_>, (handle,): (GpMatrix,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.matrices, handle.0)? {
        return Ok(answer(status));
    }
    state.matrices.remove(&handle.0);
    Ok(answer(Status::Ok))
}
