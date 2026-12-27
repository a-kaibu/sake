//! 行列を作る・複製する・消す関数。

use super::*;

/// `GdipCreateMatrix(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は恒等の行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
pub(super) fn create_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GdipCreateMatrix";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Matrix::IDENTITY, out),
    }
}

/// `GdipCreateMatrix2(m11, m12, m21, m22, dx, dy, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は要素のビットのままの行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Real, Real, Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
pub(super) fn create_matrix2(ctx: &mut Ctx<'_, '_, Gdiplus>, (m11, m12, m21, m22, dx, dy, out): (Real, Real, Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateMatrix2";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Matrix::of([m11, m12, m21, m22, dx, dy]), out),
    }
}

/// 長方形 `rect` の左上・右上・左下を三点 `places` へ移す行列を作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter で出力先に触れない。潰れた長方形なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。読み書きできなければ access violation @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va, Va), fn(u32) -> Real) -> Result<Reply, End>)]
pub(super) fn give_onto(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rect, places, out): (Va, Va, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_pointers(ctx, &[out, rect, places]) {
        return Ok(status.reply());
    }
    let rect = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(rect) => rect.map(real),
        Err(reply) => return Ok(reply),
    };
    let [a, b, c, d, e, f] = match ctx.read_or_raise::<[u32; 6]>(places)? {
        Ok(places) => places.map(real),
        Err(reply) => return Ok(reply),
    };
    match Matrix::onto(rect, [Point { x: a, y: b }, Point { x: c, y: d }, Point { x: e, y: f }]) {
        Some(matrix) => objects::give_object(ctx, api, matrix, out),
        None => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `GdipCreateMatrix3(長方形, 三点, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_onto`] の拒むもの
/// - 後: [`give_onto`] の答え @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_matrix3(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Va)) -> Result<Reply, End> {
    give_onto(ctx, "GdipCreateMatrix3", args, Real::from_bits)
}

/// `GdipCreateMatrix3I(整数の長方形, 整数の三点, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_onto`] の拒むもの
/// - 後: [`give_onto`] の答え。整数は最も近い REAL に直してから計算する @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_matrix3i(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Va)) -> Result<Reply, End> {
    give_onto(ctx, "GdipCreateMatrix3I", args, whole)
}

/// `GdipCloneMatrix(行列, 出力先)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 行列か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ要素の新しい行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix, Va)) -> Result<Reply, End>)]
pub(super) fn clone_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (GpMatrix, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneMatrix";
    match held_for_output::<Matrix>(ctx, API, matrix.0, out)? {
        Ok(matrix) => objects::give_object(ctx, API, matrix, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipDeleteMatrix(行列)`。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: 行列が NULL なら InvalidParameter、他は行列を消して Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpMatrix,)) -> Result<Reply, End>)]
pub(super) fn delete_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (handle,): (GpMatrix,)) -> Result<Reply, End> {
    objects::discard_object::<Matrix>(ctx, "GdipDeleteMatrix", handle.0)
}
