//! 矩形の塗り: FillRect・FrameRect・InvertRect。

use crate::guest::Va;
use crate::win::args::{Hbrush, Hdc};
use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// user32 の FrameRect: 論理の矩形の枠を渡したブラシで塗る (幅は 1 画素、右と下の端は含まない)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Hbrush)) -> Result<Reply, End>)]
pub(crate) fn frame_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect, brush): (Hdc, Va, Hbrush)) -> Result<Reply, End> {
    const API: &str = "FrameRect";
    let target = draw_target(ctx, API, dc.0)?;
    let brush = ctx.dll().brush_on(&target.dc, Hgdi(brush.0)).ok_or(unsupported(API, Gdi32Case::NotBrush))?;
    let [left, top, right, bottom] = read_rect(ctx, API, rect.get())?;
    // 実機は逆の矩形だと FALSE で何も描かない (kikizake lines-32 の framerect-0)。
    if right < left || bottom < top {
        return Ok(Reply::Return(FALSE));
    }
    let (l, t) = target.dc.device(left, top);
    let (r, b) = target.dc.device(right, bottom);
    let one = 1i64;
    let areas = [
        Area { left: l, top: t, right: r, bottom: t.checked_add(one).ok_or(state("矩形の枠"))? },
        Area { left: l, top: b.checked_sub(one).ok_or(state("矩形の枠"))?, right: r, bottom: b },
        Area { left: l, top: t.checked_add(one).ok_or(state("矩形の枠"))?, right: l.checked_add(one).ok_or(state("矩形の枠"))?, bottom: b.checked_sub(one).ok_or(state("矩形の枠"))? },
        Area { left: r.checked_sub(one).ok_or(state("矩形の枠"))?, top: t.checked_add(one).ok_or(state("矩形の枠"))?, right: r, bottom: b.checked_sub(one).ok_or(state("矩形の枠"))? },
    ];
    for area in areas {
        fill(ctx, API, &target, area, brush, PATCOPY)?;
    }
    Ok(Reply::Return(1))
}

/// 番地 `rect` の論理の矩形を、左上と右下の順に直して `target` の装置の座標にしたもの。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Va) -> Result<Area, End>)]
fn normalized_area(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, rect: Va) -> Result<Area, End> {
    let [left, top, right, bottom] = read_rect_normalized(ctx, api, rect.get())?;
    let (left, top) = target.dc.device(left, top);
    let (right, bottom) = target.dc.device(right, bottom);
    Ok(Area { left, top, right, bottom })
}

/// user32 の InvertRect: 論理の矩形の画素を反転する (右と下の端は含まない)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
pub(crate) fn invert_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "InvertRect";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc.0)?;
    // 実機は逆の矩形でも 1 を返す (kikizake lines-32 の invertrect-1)。FillRect と同じく正規化して反転する。
    let area = normalized_area(ctx, API, &target, rect)?;
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |_, _, old| Ok(!old))?;
    }
    Ok(Reply::Return(1))
}

/// user32 の FillRect: 選んでいないブラシで論理の矩形を塗る (PATCOPY)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Hbrush)) -> Result<Reply, End>)]
pub(crate) fn fill_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect, brush): (Hdc, Va, Hbrush)) -> Result<Reply, End> {
    const API: &str = "FillRect";
    let target = draw_target(ctx, API, dc.0)?;
    if brush.0 <= SYSTEM_COLORS {
        return Err(unsupported(API, Gdi32Case::SystemColorBrush));
    }
    let brush = ctx.dll().brush_on(&target.dc, Hgdi(brush.0)).ok_or(unsupported(API, Gdi32Case::NotBrush))?;
    // 実機は逆の矩形を正規化して塗る (kikizake lines-32 の fillrect-2・fillrect-23)。
    let area = normalized_area(ctx, API, &target, rect)?;
    fill(ctx, API, &target, area, brush, PATCOPY)?;
    Ok(Reply::Return(1))
}
