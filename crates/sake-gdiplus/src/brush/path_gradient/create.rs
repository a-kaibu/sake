//! パスのグラデーションの筆を作る。

use super::*;

/// 道のグラデーション `gradient` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: `gradient` が `None` なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。書けなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
pub(super) fn give_gradient(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, gradient: Option<PathGradient>, out: Va) -> Result<Reply, End> {
    match gradient {
        Some(gradient) => objects::give_object(ctx, api, Brush::PathGradient(gradient), out),
        None => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `count` 個の点 `points` の囲む筆を作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`objects::read_points`] と [`give_gradient`] の拒むもの
/// - 後: [`PathGradient::around`] の拒む点か塗り方なら NULL を書いて OutOfMemory、他は中心が不透明な黒の筆のポインタを書いて Ok。点を読めなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, usize), u32, Va, fn(u32) -> Real) -> Result<Reply, End>)]
pub(super) fn give_around(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, points: (Va, usize), wrap: u32, out: Va, real: fn(u32) -> Real) -> Result<Reply, End> {
    let points = match objects::read_points(ctx, api, points, real)? {
        Ok(points) => points,
        Err(reply) => return Ok(reply),
    };
    give_gradient(ctx, api, PathGradient::around(&points, Fresh { color: BLACK, wrap }), out)
}

/// `GdipCreatePathGradient(点の並び, 数, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_around`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、点が NULL か数が負なら NULL を書いて OutOfMemory、他は [`give_around`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_create_path_gradient(ctx: &mut Ctx<'_, '_, Gdiplus>, (points, count, wrap, out): (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePathGradient";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) if points.get() != 0 => give_around(ctx, API, (points, count), wrap.0, out, Real::from_bits),
        Ok(_) | Err(_) => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePathGradientFromPath(道, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`give_gradient`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、道が NULL なら NULL を書いて OutOfMemory、他は、道の全ての点 (曲線の制御点も) を囲む点とし、中心の色が白で塗り方が 4 (WrapModeClamp) の筆の、[`give_gradient`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_create_path_gradient_from_path(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, out): (GpPath, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePathGradientFromPath";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match objects::held_object::<Path>(ctx, API, path.0)? {
        Ok(path) => give_gradient(ctx, API, PathGradient::around(&path.points(), Fresh { color: WHITE, wrap: CLAMP }), out),
        Err(_) => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePathGradientI(整数の点の並び, 数, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_around`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、点か出力先が NULL なら InvalidParameter、数が負なら OutOfMemory で、出力先に触れない。他は [`give_around`] の答えで、整数は最も近い REAL に直す @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_create_path_gradient_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (points, count, wrap, out): (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePathGradientI";
    if let Some(status) = objects::refused_pointers(ctx, &[out, points]) {
        return Ok(status.reply());
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => give_around(ctx, API, (points, count), wrap.0, out, whole),
        Err(_) => Ok(Status::OutOfMemory.reply()),
    }
}
