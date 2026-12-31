//! 道のグラデーションの筆を作る関数。作る計算は [`sake_gdiplus_rules::path_gradient`] にある。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::path_gradient::{CLAMP, Fresh, PathGradient};
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, EnumNumber, GpPath};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::objects::{Shelf, answer, give, give_nothing, held, refused, rows, whole};

/// 点の並びから作った筆の、中心の色 (不透明な黒)。
const BLACK: u32 = 0xff00_0000;
/// 道から作った筆の、中心の色 (不透明な白)。
const WHITE: u32 = 0xffff_ffff;

/// 道のグラデーション `gradient` のポインタを `out` へ書く。作れなければ NULL を書いて OutOfMemory。
fn give_gradient(mut state: State<'_>, gradient: Option<PathGradient>, out: Va) -> Result<Answer, Halt> {
    match gradient {
        Some(gradient) => give(Shelf { made: state.made, table: state.brushes }, &mut state.guest, Brush::PathGradient(gradient), out),
        None => give_nothing(&mut state.guest, Status::OutOfMemory, out),
    }
}

/// `count` 個の点を読み、その周りの筆を作る。
fn around(mut state: State<'_>, (points, count): (Va, usize), wrap: u32, out: Va, real: fn(u32) -> Real) -> Result<Answer, Halt> {
    let points: Vec<Point> = rows::<2>(&mut state.guest, points, count)?.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) }).collect();
    give_gradient(state, PathGradient::around(&points, Fresh { color: BLACK, wrap }).map(|brush| brush.outlined(points)), out)
}

/// `GdipCreatePathGradient(点の並び, 数, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、点が多ければ `ManyPoints`、読み書きできなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。点が NULL か数が負なら NULL を書いて OutOfMemory、他は点の周りの筆 @test(sake_gdiplus_core::brush::calls::tests::a_gradient_is_made_around_points_or_a_path)
pub fn create_path_gradient(mut state: State<'_>, (points, count, wrap, out): (Va, DataLength, EnumNumber, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) if points.get() != 0 => around(state, (points, count), wrap.0, out, Real::from_bits),
        Ok(_) | Err(_) => give_nothing(&mut state.guest, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePathGradientI(整数の点の並び, 数, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、点が多ければ `ManyPoints`、読み書きできなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、点か出力先が NULL なら InvalidParameter。数が負なら出力先に触れずに OutOfMemory、他は点の周りの筆 @test(sake_gdiplus_core::brush::calls::tests::a_gradient_is_made_around_points_or_a_path)
pub fn create_path_gradient_i(state: State<'_>, (points, count, wrap, out): (Va, DataLength, EnumNumber, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out, points]) {
        return Ok(answer(status));
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => around(state, (points, count), wrap.0, out, whole),
        Err(_) => Ok(answer(Status::OutOfMemory)),
    }
}

/// `GdipCreatePathGradientFromPath(道, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。道が NULL なら NULL を書いて OutOfMemory、他は道の点の周りの、塗り方が 4 の白い中心の筆 @test(sake_gdiplus_core::brush::calls::tests::a_gradient_is_made_around_points_or_a_path)
pub fn create_path_gradient_from_path(state: State<'_>, (path, out): (GpPath, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    let gradient = match held(state.paths, path.0)? {
        Ok(path) => PathGradient::around(&path.points(), Fresh { color: WHITE, wrap: CLAMP }),
        Err(_) => None,
    };
    give_gradient(state, gradient, out)
}
