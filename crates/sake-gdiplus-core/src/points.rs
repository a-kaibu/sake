//! ゲストの点の並びを読んで移して書く処理。

use sake_gdiplus_rules::Point;
use sake_vector::real::Real;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::{MOST_POINTS, words};

/// REAL の点 `count` 個を順に `transform` して、その場に書く。触れられない点で止まり、その前の点は変わっている。
pub(crate) fn reals(guest: &mut Guest<'_>, points: Va, count: i32, transform: impl Fn(Point) -> Point) -> Result<(), Halt> {
    let mut at = points;
    for _ in 0..count {
        let [x] = words::<1>(guest, at)?;
        let [y] = words::<1>(guest, at.wrapping_add(4))?;
        let Point { x, y } = transform(Point { x: Real::from_bits(x), y: Real::from_bits(y) });
        guest.write(at, &x.bits().to_le_bytes())?;
        guest.write(at.wrapping_add(4), &y.bits().to_le_bytes())?;
        at = at.wrapping_add(8);
    }
    Ok(())
}

/// INT の点 `count` 個を `whole` で REAL の写しに読む。多すぎれば `ManyPoints`。
pub(crate) fn read_wholes(guest: &mut Guest<'_>, points: Va, count: usize, whole: impl Fn(i32) -> Real) -> Result<Vec<Point>, Halt> {
    if count > MOST_POINTS {
        return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
    }
    let mut copy = Vec::new();
    let mut at = points;
    for _ in 0..count {
        let [x, y] = words::<2>(guest, at)?;
        copy.push(Point { x: whole(x.cast_signed()), y: whole(y.cast_signed()) });
        at = at.wrapping_add(8);
    }
    Ok(copy)
}

/// 写し `copy` を `transform` して `to_int` で丸め、INT の点に書き戻す。
pub(crate) fn write_wholes(guest: &mut Guest<'_>, points: Va, copy: &[Point], transform: impl Fn(Point) -> Point, to_int: impl Fn(Real) -> u32) -> Result<(), Halt> {
    let mut at = points;
    for point in copy {
        let Point { x, y } = transform(*point);
        guest.write(at, &to_int(x).to_le_bytes())?;
        guest.write(at.wrapping_add(4), &to_int(y).to_le_bytes())?;
        at = at.wrapping_add(8);
    }
    Ok(())
}
