//! クリップ領域の関数: `IntersectClipRect`・`ExcludeClipRect`・`OffsetClipRgn`・`SelectClipRgn`・`ExtSelectClipRgn`・
//! `GetClipRgn`・`GetClipBox`・`PtVisible`・`RectVisible`。
//!
//! 全て Windows 実機 (guest/gdiclip.golden・guest/bufpaint.golden・guest/gdibadptr.golden) と kikizake の GDI.CLIP で測った。

#[cfg(test)]
mod tests;

mod meta;
mod painted;

pub use meta::{get_meta_rgn, get_random_rgn, set_meta_rgn};
pub use painted::{fill_rgn, frame_rgn, invert_rgn, paint_rgn};

use sake_core::end::Broken;
use sake_raster::geom::Point;
use sake_winapi::args::{Coord, Hdc, Hrgn, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::canvas::{Canvas, clipped, surface_bounds};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::figures::clip_box_bytes;
use crate::measures::displaced;
use crate::regions::{COMPLEXREGION, NULLREGION, Regions, SIMPLEREGION, complexity};
use crate::state::DcState;
use crate::surface::{Area, Held, Region};
use crate::windowed::WindowSurfaces;
use sake_raster::gdi::region::{Mode, combine_scanline};

/// 処理の関数が借りる状態。
pub trait Table: Canvas + Regions {
    /// DC の状態。DC でなければ `None`。
    fn dc(&self, dc: Hgdi) -> Option<&DcState>;

    /// 書き換える DC の状態。
    fn dc_mut(&mut self, dc: Hgdi) -> Option<&mut DcState>;

    /// ウィンドウの面。
    fn windows(&self) -> &WindowSurfaces;

    /// 標準の色空間のハンドル。
    fn standard_space(&self) -> Hgdi;

    /// パレット `handle` が中間調のパレットか。パレットでなければ偽。
    fn halftone_palette(&self, handle: Hgdi) -> bool;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Clipping<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// RECT を置くゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 描画の途中のメモリの障害は、呼んだ側の access violation でなく内部の不変条件の違反。
pub(crate) const fn drawn(halt: Halt) -> Halt {
    match halt {
        Halt::Fault(_) => Halt::Broken(Broken::State("描画のメモリの障害")),
        other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_)) => other,
    }
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// DC の状態。DC でなければ扱わない。
pub(crate) fn current(table: &dyn Table, dc: Hdc) -> Result<&DcState, Halt> {
    table.dc(Hgdi(dc.0)).ok_or_else(|| refused(Gdi32Case::NotDc))
}

/// 書き換える DC の状態。
pub(crate) fn current_mut(table: &mut dyn Table, dc: Hgdi) -> Result<&mut DcState, Halt> {
    table.dc_mut(dc).ok_or(Halt::Broken(Broken::State("DC が無い")))
}

/// 写像が平行移動だけの DC の、論理の点から装置の点へのずれ。
pub(crate) fn shift(dc: &DcState) -> Result<Point<i64>, Halt> {
    dc.place().map().shift().ok_or_else(|| refused(Gdi32Case::MappedDrawing))
}

/// クリップ用の対角の 2 点を、装置の座標で左上と右下にそろえる。
fn clip_rect(by: Point<i64>, [x0, y0, x1, y1]: [i32; 4]) -> Area {
    let first = displaced(Point { x: x0, y: y0 }, by);
    let second = displaced(Point { x: x1, y: y1 }, by);
    Area { left: first.x.min(second.x), top: first.y.min(second.y), right: first.x.max(second.x), bottom: first.y.max(second.y) }
}

/// クリップを保存・照会するときは、切った後でつながる帯を一つにする。描画だけなら帯をつなぎ直す必要はない。
fn clip_to_rect(region: &Region, rect: Area) -> Region {
    if region.areas().len() <= 1 {
        region.intersect(rect)
    } else {
        combine_scanline(region.areas(), &[rect], Mode::And)
    }
}

/// 面の全体と、それをシステムの clip と DC の clip で切ったもの。
struct Seen {
    bounds: Area,
    region: Region,
}

/// DC の見える領域。
fn visible(table: &dyn Table, dc: &DcState) -> Result<Seen, Halt> {
    let bounds = surface_bounds(table, dc)?;
    Ok(Seen { bounds, region: clipped(table.windows(), dc, bounds) })
}

/// 矩形を装置の座標にして clip と交差する。初回は常に `COMPLEXREGION`。
///
/// # Errors
///
/// DC でないハンドルと、平行移動でない写像。
pub fn intersect_clip_rect(lent: Clipping<'_>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    let held = current(lent.table, dc)?;
    let rect = clip_rect(shift(held)?, [left.0, top.0, right.0, bottom.0]);
    // kikizake GDI.CLIP.AGAIN — 戻り値には更新前の clip の形も効く。
    let (clip, code) = match &held.clip {
        Some(old) => {
            let clip = clip_to_rect(old.points(), rect);
            let null = clip.is_empty() && (rect.is_empty() || complexity(old.points()) != SIMPLEREGION);
            (clip, if null { NULLREGION } else { COMPLEXREGION })
        }
        None => (Region::rect(rect), COMPLEXREGION),
    };
    current_mut(lent.table, Hgdi(dc.0))?.clip = Some(clip.into());
    Ok(Answer::new(code))
}

/// `PtVisible`: 面の範囲と clip の重なりの中なら 1。左端・上端を含み、右端・下端は含まない。NULL の DC は -1。
///
/// # Errors
///
/// DC でないハンドル、画面の DC、平行移動でない写像。
pub fn pt_visible(lent: Clipping<'_>, (dc, x, y): (Hdc, Coord, Coord)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0xffff_ffff));
    }
    let held = current(lent.table, dc)?;
    let seen = visible(lent.table, held)?;
    let at = displaced(Point { x: x.0, y: y.0 }, shift(held)?);
    Ok(Answer::new(u32::from(seen.region.contains(at))))
}

/// `RectVisible`: 重なりが少しでもあれば 1。NULL の DC は -1、NULL か読めない RECT なら 0 (最後のエラーは変えない)。
///
/// # Errors
///
/// DC でないハンドル、画面の DC、平行移動でない写像。
pub fn rect_visible(mut lent: Clipping<'_>, (dc, rect): (Hdc, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0xffff_ffff));
    }
    if rect.get() == 0 {
        return Ok(Answer::new(0));
    }
    // 読めない矩形は FALSE (guest/gdibadptr.golden の rectvis)。
    let bytes = match lent.guest.read::<16>(rect) {
        Err(Halt::Fault(_)) => return Ok(Answer::new(0)),
        read => read?,
    };
    let [left, top, right, bottom] = bytes.as_chunks::<4>().0.try_into().map(|words: [[u8; 4]; 4]| words.map(i32::from_le_bytes)).map_err(|_| Halt::Broken(Broken::State("RECT の語")))?;
    let held = current(lent.table, dc)?;
    let seen = visible(lent.table, held)?;
    let query = clip_rect(shift(held)?, [left, top, right, bottom]);
    Ok(Answer::new(u32::from(seen.region.overlaps_rect(query))))
}

/// `OffsetClipRgn`: clip をずらし、ずらした後の複雑さを返す。NULL の DC は 0、clip が無ければ `SIMPLEREGION`。
///
/// # Errors
///
/// DC でないハンドル。
pub fn offset_clip_rgn(lent: Clipping<'_>, (dc, x, y): (Hdc, Coord, Coord)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    let Some(clip) = &current(lent.table, dc)?.clip else { return Ok(Answer::new(SIMPLEREGION)) };
    let moved = clip.offset(Point { x: i64::from(x.0), y: i64::from(y.0) });
    let code = complexity(moved.points());
    current_mut(lent.table, Hgdi(dc.0))?.clip = Some(moved);
    Ok(Answer::new(code))
}

/// `ExcludeClipRect`: clip から矩形を抜く。残りが単一矩形でも `COMPLEXREGION` (kikizake GDI.CLIP.EXRESULT)。
///
/// # Errors
///
/// DC でないハンドル、平行移動でない写像、clip の無い画面の DC。
pub fn exclude_clip_rect(lent: Clipping<'_>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    let held = current(lent.table, dc)?;
    let rect = clip_rect(shift(held)?, [left.0, top.0, right.0, bottom.0]);
    // 抜くのは clip そのもの。面で切るのは表示や照会のときだけ。
    let region = match &held.clip {
        Some(clip) => combine_scanline(clip.points().areas(), &[rect], Mode::Diff),
        None => combine_scanline(&[surface_bounds(lent.table, held)?], &[rect], Mode::Diff),
    };
    let code = if region.is_empty() { NULLREGION } else { COMPLEXREGION };
    current_mut(lent.table, Hgdi(dc.0))?.clip = Some(region.into());
    Ok(Answer::new(code))
}

/// `GetClipBox`: clip の領域 (無ければ面の全体) と面の全体の重なりを囲む矩形を、DC の論理の座標で返す。重なりが空なら
/// `NULLREGION` で矩形は 0、1 つの矩形なら `SIMPLEREGION`、他は `COMPLEXREGION`。NULL の DC は 0 (guest/bufpaint.golden の clipbox)。
///
/// # Errors
///
/// DC でないハンドル、画面の DC、平行移動でない写像、書けない RECT。
pub fn get_clip_box(mut lent: Clipping<'_>, (dc, rect): (Hdc, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    let held = current(lent.table, dc)?;
    let Seen { bounds, region } = visible(lent.table, held)?;
    let code = if region.areas().len() > 1 { complexity(&clip_to_rect(&region, bounds)) } else { complexity(&region) };
    let by = displaced(Point { x: 0, y: 0 }, shift(held)?);
    let bytes = clip_box_bytes(region.bounds(), by);
    refuse_fault(lent.guest.write(rect, &bytes), Gdi32Case::UnwritableRect)?;
    Ok(Answer::new(code))
}

/// `SelectClipRgn`: DC の clip を領域の写しにして、面との重なりの複雑さを返す。NULL は clip を外して `SIMPLEREGION`。
///
/// # Errors
///
/// DC でないハンドル、領域でないハンドル、画面の DC。
pub fn select_clip_rgn(lent: Clipping<'_>, (dc, region): (Hdc, Hrgn)) -> Result<Answer, Halt> {
    select_clip(lent.table, (dc, region), Mode::Copy)
}

/// `ExtSelectClipRgn`: clip と領域をモードで組み合わせる。NULL は `COPY` だけ clip を外し、他のモードや不正なモードは 0。
///
/// # Errors
///
/// DC でないハンドル、領域でないハンドル、画面の DC。
pub fn ext_select_clip_rgn(lent: Clipping<'_>, (dc, region, mode): (Hdc, Hrgn, Number)) -> Result<Answer, Halt> {
    let Some(mode) = Mode::of(mode.0) else { return Ok(Answer::new(0)) };
    select_clip(lent.table, (dc, region), mode)
}

/// 領域の写しを使って clip を更新する。
fn select_clip(table: &mut dyn Table, (dc, region): (Hdc, Hrgn), mode: Mode) -> Result<Answer, Halt> {
    current(table, dc)?;
    if region.0 == 0 {
        if mode != Mode::Copy {
            return Ok(Answer::new(0));
        }
        current_mut(table, Hgdi(dc.0))?.clip = None;
        return Ok(Answer::new(SIMPLEREGION));
    }
    let region = table.region(Hgdi(region.0)).ok_or_else(|| refused(Gdi32Case::NotRegion))?.clone();
    Ok(Answer::new(combine_clip(table, (dc, mode), region)?))
}

/// clip を領域 `region` と `mode` で合わせ、面との重なりの複雑さを返す。clip が無いときの OR・XOR・DIFF は面全体との演算。
///
/// # Errors
///
/// DC でないハンドルと画面の DC。
pub fn combine_clip(table: &mut dyn Table, (dc, mode): (Hdc, Mode), region: Held) -> Result<u32, Halt> {
    let held = current(table, dc)?;
    let bounds = surface_bounds(table, held)?;
    let clip = match (&held.clip, mode) {
        (_, Mode::Copy) | (None, Mode::And) => region,
        (None, _) => combine_scanline(&[bounds], region.points().areas(), mode).into(),
        (Some(old), _) => combine_scanline(old.points().areas(), region.points().areas(), mode).into(),
    };
    // GetClipRgn と OffsetClipRgn は面の外も使う。戻り値だけ meta 領域と面との重なりで測る。
    let seen = match &held.meta {
        Some(meta) => combine_scanline(meta.points().areas(), clip.points().areas(), Mode::And),
        None => clip.points().clone(),
    };
    let code = complexity(&clip_to_rect(&seen, bounds));
    current_mut(table, Hgdi(dc.0))?.clip = Some(clip);
    Ok(code)
}

/// `GetClipRgn`: clip を領域に写して 1。clip が無ければ 0 で領域は変えない。NULL の領域なら 0。
///
/// # Errors
///
/// DC でないハンドルと、領域でないハンドル。
pub fn get_clip_rgn(lent: Clipping<'_>, (dc, region): (Hdc, Hrgn)) -> Result<Answer, Halt> {
    let held = current(lent.table, dc)?;
    if region.0 == 0 {
        return Ok(Answer::new(0));
    }
    let Some(clip) = held.clip.clone() else { return Ok(Answer::new(0)) };
    *lent.table.region_mut(Hgdi(region.0)).ok_or_else(|| refused(Gdi32Case::NotRegion))? = clip;
    Ok(Answer::new(1))
}
