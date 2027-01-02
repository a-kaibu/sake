//! 線と図形を描く関数: 行き先 (記録の途中のパスか描ける面) と、点の列の読み取り。
//!
//! ペンで引く関数は [`Paper`] を受け取り、その作り手は [`sink`] だけなので、パスを記録している DC の面へ
//! 線を引くことはできない。

pub mod arcs;
pub mod boxes;
pub mod draw;
pub mod lines;
pub mod polys;
#[cfg(kani)]
mod proofs;
mod sink;
mod world;
#[cfg(test)]
mod tests;

use sake_raster::gdi::figure::{Spot, whole};
use sake_raster::gdi::map::{Bits, Mapping};
use sake_raster::gdi::plane::{Frame, Plane};
use sake_raster::gdi::wide::Diameter;
use sake_raster::geom::Point;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use self::sink::Paper;
use crate::clipping::shift;
use crate::cases::Gdi32Case;
use crate::clipping::{Table, drawn};
use crate::dc::Hgdi;
use crate::measures::displaced;
use crate::paint::Points;
use crate::placement::Start;
use crate::state::DcState;
use crate::stroke::{Board, PenDraw};

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(what))
}

/// 直径 `pen` の PS_INSIDEFRAME のペンで引く図形の箱。ペンが無ければ `boxed_in` のまま。
fn framed_within(pen: Option<Diameter>, boxed_in: Option<Frame>) -> Result<Option<Frame>, Halt> {
    let Some(pen) = pen else { return Ok(boxed_in) };
    let Some(boxed_in) = boxed_in else { return Ok(None) };
    boxed_in.inside(pen).map(Some).ok_or(refused(Gdi32Case::InsideFrameShape))
}

/// 面 `paper` の表とメモリを借りて `draw` を呼ぶ。
fn on<T>(table: &mut dyn Table, guest: &mut Guest<'_>, paper: &Paper, draw: impl FnOnce(&mut Board<'_, '_>) -> Result<T, Halt>) -> Result<T, Halt> {
    draw(&mut Board { canvas: table, guest, dc: paper.dc(), target: paper.target(), lit: sake_ordered::BTreeSet::default() }).map_err(drawn)
}

/// 点を写すだけで描ける描画の、論理の点の写し方。
#[derive(Clone, Copy, Debug)]
enum Lay {
    /// 平行移動。
    Shift(Point<i64>),
    /// 伸縮か裏返しのある写像。点ごとに `LPtoDP` と同じ丸めで写す。
    Mapped(Mapping, Bits),
}

impl Lay {
    /// 論理の点の装置の点。
    fn point(&self, x: i32, y: i32) -> Point<i64> {
        match self {
            Lay::Shift(by) => displaced(Point { x, y }, *by),
            Lay::Mapped(map, bits) => {
                let Point { x, y } = map.to_device(Point { x, y }, *bits);
                Point { x: i64::from(x), y: i64::from(y) }
            }
        }
    }
}

/// 点を写すだけで写像の下でも描ける描画。
#[derive(Clone, Copy)]
enum Drawn<'a> {
    /// `LineTo` の一本の線。
    Line(&'a PenDraw),
    /// `Rectangle` の枠と中。
    Frame(&'a PenDraw),
}

/// 描くものの点の写し方。
///
/// 世界の変換が回転か傾けを持つ、線が世界の変換の下にある、伸縮のある写像の太いペンや x を 3/2 倍以上に伸ばす幅 1 の
/// ペンの線は扱わない。
fn lay(paper: &Paper, bits: Bits, drawn: Drawn<'_>) -> Result<Lay, Halt> {
    let map = paper.target().dc.place().map();
    if let Some(by) = map.shift() {
        return Ok(Lay::Shift(by));
    }
    let points = map.upright()
        && match drawn {
            Drawn::Line(pen) => pen.tip.is_some() || (!map.worldly() && pen.cosmetic() && !(pen.width == 1 && !pen.null() && map.stretches_across())),
            Drawn::Frame(pen) => pen.magnified || pen.tip.is_some() || pen.cosmetic(),
        };
    if !points {
        return Err(refused(Gdi32Case::MappedDrawing));
    }
    let mut settled = *map;
    settled.settle();
    Ok(Lay::Mapped(settled, bits))
}

/// 箱に入る図形の点の写し方: 平行移動と整数倍の拡大だけ。
fn figure_lay(dc: &DcState, bits: Bits) -> Result<Lay, Halt> {
    let map = dc.place().map();
    if let Some(by) = map.shift() {
        return Ok(Lay::Shift(by));
    }
    if !map.maps_corners() {
        return Ok(Lay::Shift(shift(dc)?));
    }
    let mut settled = *map;
    settled.settle();
    Ok(Lay::Mapped(settled, bits))
}

/// DC の今の位置の装置の点: `ArcTo` の後なら弧の終わりの点、他は今の位置を `lay` で写した画素。
fn placed(dc: &DcState, lay: &Lay) -> Spot {
    match dc.place().start() {
        Start::Device(at) | Start::Closed { at, .. } => at,
        Start::Logical([x, y]) => whole(lay.point(x, y)),
    }
}

/// 点の列の `index` 番目を論理の座標のまま読む。読めなければ `None`。
fn readable_point(guest: &mut Guest<'_>, points: Va, index: u32) -> Result<Option<[i32; 2]>, Halt> {
    let at = Points(points.get()).at(index).ok_or(broken("点の場所"))?;
    match guest.read::<8>(Va::new(at)) {
        Ok([x0, x1, x2, x3, y0, y1, y2, y3]) => Ok(Some([i32::from_le_bytes([x0, x1, x2, x3]), i32::from_le_bytes([y0, y1, y2, y3])])),
        Err(Halt::Fault(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

/// 点の列を論理の座標のまま読む。読めない点があれば `None`。
fn logical_points(guest: &mut Guest<'_>, points: Va, count: u32) -> Result<Option<Vec<[i32; 2]>>, Halt> {
    let mut found = Vec::new();
    for index in 0..count {
        let Some(point) = readable_point(guest, points, index)? else { return Ok(None) };
        found.push(point);
    }
    Ok(Some(found))
}

/// 点の列を読んで 28.4 の装置の座標にする。読めない点があれば `None`。
fn readable_spots(guest: &mut Guest<'_>, plane: &Plane, points: Va, count: u32) -> Result<Option<Vec<Spot>>, Halt> {
    let logical = logical_points(guest, points, count)?;
    Ok(logical.map(|points| points.into_iter().map(|[x, y]| plane.spot(Point { x, y })).collect()))
}

/// [`readable_spots`] と同じ。読めない点がある列は扱わない。
fn spots(guest: &mut Guest<'_>, plane: &Plane, points: Va, count: u32) -> Result<Vec<Spot>, Halt> {
    readable_spots(guest, plane, points, count)?.ok_or(refused(Gdi32Case::UnreadablePoint))
}

/// 点の列の `index` 番目を読んで現在の位置にする (論理の座標)。
fn reach_point(table: &mut dyn Table, guest: &mut Guest<'_>, dc: Hgdi, points: Va, index: u32) -> Result<(), Halt> {
    let logical = readable_point(guest, points, index)?.ok_or(refused(Gdi32Case::UnreadablePoint))?;
    table.dc_mut(dc).ok_or(broken("DC が無い"))?.reach(logical);
    Ok(())
}
