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
    let [left, top, right, bottom] = match read_rect_bottom_first(ctx, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    // 実機は逆の矩形だと FALSE で何も描かない (kikizake lines-32 の framerect-0)。
    if right < left || bottom < top {
        return Ok(Reply::Return(FALSE));
    }
    let [(l, t), (r, b)] = target.dc.shift(API)?.points([(left, top), (right, bottom)]);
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
    let [(left, top), (right, bottom)] = target.dc.shift(api)?.points([(left, top), (right, bottom)]);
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
    let [left, top, right, bottom] = match read_rect_bottom_first(ctx, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let [(x0, y0), (x1, y1)] = target.dc.shift(API)?.points([(left, top), (right, bottom)]);
    let area = Area { left: x0.min(x1), top: y0.min(y1), right: x0.max(x1), bottom: y0.max(y1) };
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |_, _, old| Ok(!old))?;
    }
    Ok(Reply::Return(1))
}

/// user32 の DrawFocusRect: 論理の矩形の枠に点線を排他的論理和で描く (日本語版 Windows 808 の guest/wizlist.ja-golden)。
///
/// # 契約
/// - 拒む: DC でない、読めない RECT、面積の無い矩形、黒でない文字の色、[`super::super::look::dots`] の拒むものは `End`
/// - 後: 枠の、x + y が奇数の画素と背景の色の排他的論理和をとって 1。最後のエラーは変えない @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の辺を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
pub(crate) fn draw_focus_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect): (Hdc, Va)) -> Result<Reply, End> {
    let (dc, rect) = (dc.0, rect.get());
    const API: &str = "DrawFocusRect";
    let target = draw_target(ctx, API, dc)?;
    let refuse = || unsupported(API, Gdi32Case::FocusTextColor);
    let (text, back) = ctx.dll().control_colors(Hgdi(dc)).ok_or_else(refuse)?;
    if text.word() != 0 {
        return Err(refuse());
    }
    let mask = back.plain().ok_or_else(refuse)?;
    let [left, top, right, bottom] = read_rect(ctx, API, rect)?;
    if right <= left || bottom <= top {
        return Err(unsupported(API, Gdi32Case::FocusRectEmpty));
    }
    let [(l, t), (r, b)] = target.dc.shift(API)?.points([(left, top), (right, bottom)]);
    super::super::look::dots(ctx, &target, Area { left: l, top: t, right: r, bottom: b }, mask)?;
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
