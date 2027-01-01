//! `GdipAddPathCurve` と `GdipAddPathClosedCurve` の仲間。張りを渡さないと 0.5。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::path::spline::{Spline, Stretch};
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, GpPath, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use super::building::{counted, edit};
use crate::objects::{answer, whole};

/// 足す曲線の形。
#[derive(Clone, Copy)]
enum Form {
    /// 開いた曲線。区間が無ければ点の全て。
    Open(Option<Stretch>),
    /// 閉じた曲線。
    Closed,
}

/// ゲストの点を通る曲線を足す。
fn curved(mut state: State<'_>, path: GpPath, (at, count): (Va, DataLength), (real, tension, form): (fn(u32) -> Real, Real, Form)) -> Result<Answer, Halt> {
    let count = match counted(path, count) {
        Ok(count) => count,
        Err(status) => return Ok(answer(status)),
    };
    let points: Vec<Point> = state.points((at, count), real)?;
    let spline = Spline { points: &points, tension };
    edit(state, path, |found: &mut Path| match form {
        Form::Open(stretch) => match stretch.or_else(|| Stretch::whole(points.len())) {
            Some(stretch) => found.add_curve(&spline, stretch),
            None => Status::InvalidParameter,
        },
        Form::Closed => found.add_closed_curve(&spline),
    })
}

/// 張りを渡さない呼び出しの張り。
const HALF: Real = Real::HALF;

/// `GdipAddPathCurve`。
///
/// # 契約
/// - 後: 張り 0.5 の開いた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_curve(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (Real::from_bits, HALF, Form::Open(None)))
}

/// `GdipAddPathCurve2`。
///
/// # 契約
/// - 後: 開いた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_curve2(state: State<'_>, (path, at, count, tension): (GpPath, Va, DataLength, Real)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (Real::from_bits, tension, Form::Open(None)))
}

/// `GdipAddPathCurve3`。
///
/// # 契約
/// - 後: 点の一部を通る開いた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_curve3(state: State<'_>, (path, at, count, offset, segments, tension): (GpPath, Va, DataLength, Number, Number, Real)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (Real::from_bits, tension, Form::Open(Some(Stretch { offset: offset.0.cast_signed(), segments: segments.0.cast_signed() }))))
}

/// `GdipAddPathClosedCurve`。
///
/// # 契約
/// - 後: 張り 0.5 の閉じた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_closed_curve(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (Real::from_bits, HALF, Form::Closed))
}

/// `GdipAddPathClosedCurve2`。
///
/// # 契約
/// - 後: 閉じた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_closed_curve2(state: State<'_>, (path, at, count, tension): (GpPath, Va, DataLength, Real)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (Real::from_bits, tension, Form::Closed))
}

/// `GdipAddPathCurveI`。
///
/// # 契約
/// - 後: 張り 0.5 の開いた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_curve_i(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (whole, HALF, Form::Open(None)))
}

/// `GdipAddPathCurve2I`。
///
/// # 契約
/// - 後: 開いた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_curve2_i(state: State<'_>, (path, at, count, tension): (GpPath, Va, DataLength, Real)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (whole, tension, Form::Open(None)))
}

/// `GdipAddPathCurve3I`。
///
/// # 契約
/// - 後: 点の一部を通る開いた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_curve3_i(state: State<'_>, (path, at, count, offset, segments, tension): (GpPath, Va, DataLength, Number, Number, Real)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (whole, tension, Form::Open(Some(Stretch { offset: offset.0.cast_signed(), segments: segments.0.cast_signed() }))))
}

/// `GdipAddPathClosedCurveI`。
///
/// # 契約
/// - 後: 張り 0.5 の閉じた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_closed_curve_i(state: State<'_>, (path, at, count): (GpPath, Va, DataLength)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (whole, HALF, Form::Closed))
}

/// `GdipAddPathClosedCurve2I`。
///
/// # 契約
/// - 後: 閉じた曲線を足す @test(sake::guests gdipcrv::the_default_host_matches_windows)
pub fn add_path_closed_curve2_i(state: State<'_>, (path, at, count, tension): (GpPath, Va, DataLength, Real)) -> Result<Answer, Halt> {
    curved(state, path, (at, count), (whole, tension, Form::Closed))
}
